import assert from 'node:assert/strict'
import { once } from 'node:events'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { WebSocketServer } from 'ws'
import { Events } from '../events.mjs'
import { captureListings } from '../test/listing-fixture.mjs'
import { startPreInspector, startReleaseInspector } from './legacy.mjs'

const target = 'org.velalab.exitprobe'
const directory = '/data/quickapp/app'
const run = 'vapp --jsdebugger=10.0.2.15:101 app/' + target
const prefix = '[61] [ap] [AIOTJS] '

async function mock(t, app = target, frame) {
  const home = await mkdtemp(path.join(tmpdir(), 'pre-cdp-'))
  t.after(() => rm(home, { recursive: true, force: true }))
  const miwear = !!frame
  if (miwear) await writeFile(path.join(home, 'debugger_ip.cfg'), '10.0.2.15:101\n')
  const server = new WebSocketServer({ host: '127.0.0.1', port: 0 })
  t.after(async () => {
    for (const socket of server.clients) socket.terminate()
    await new Promise(resolve => server.close(resolve))
  })
  await once(server, 'listening')
  const sent = []
  server.on('connection', socket => {
    socket.send(JSON.stringify({ method: 'Runtime.executionContextCreated', params: { context: { id: 3 } } }))
    for (const name of miwear ? ['org.example.other', app] : [app]) {
      socket.send(JSON.stringify({
        method: 'Debugger.scriptParsed', params: { url: 'file://' + directory + '/' + name + '/app.js' }
      }))
    }
    socket.on('message', bytes => {
      const { id, method } = JSON.parse(bytes)
      sent.push(method)
      if (method === 'Runtime.getHeapUsage') socket.send(JSON.stringify({ id, result: { usedSize: 12 } }))
      if (miwear && method === 'DOM.getDocument') {
        socket.send(JSON.stringify({ method: 'Page.frameNavigated', params: { frame: { id: frame } } }))
        socket.send(JSON.stringify({ id, result: { root: {} } }))
      }
    })
  })
  const log = new Events(20)
  let running = false, config
  const session = {
    device: { home, image: { id: miwear ? 'vela-release-4.0' : 'vela-pre-4.0' } }, log,
    kit: { assets: home },
    status: () => ({ serial: 'emulator-5554', legacyPort: String(server.address().port), installerMarker: 'ready' }),
    async push(local, remote) {
      assert.equal(remote, '/data/debugger_ip.cfg')
      config = await readFile(local)
    },
    async shell(cmd) {
      if (cmd === 'rm /data/debugger_ip.cfg') {
        config = undefined
        return { stdout: '', stderr: '' }
      }
      assert.equal(cmd, miwear ? 'am start ' + target : run + ' &')
      running = true
      if (miwear) log.append({ text: "[init_debugger_ip:48] Set debugger ip: '10.0.2.15:101" })
      log.append({ text: prefix + 'start cdp server success.' })
      log.append({ text: prefix + 'Launching App - hap://app/' + target + ' ...' })
      log.append({ text: prefix + 'wait show_event_sem_ OK' })
      if (miwear) log.append({ text: 'quickapp_state_trans: ' + target + ': [toFG]-->[forground]' })
      return { stdout: miwear ? '' : 'vapp [55:100]', stderr: '' }
    },
    async pull(source, file) {
      if (source === '/data/debugger_ip.cfg') return writeFile(file, config)
      assert.equal(source, directory + '/' + target + '/manifest.json')
      await writeFile(file, JSON.stringify({ package: target }))
    }
  }
  captureListings(session, cmd => {
    if (cmd === 'ls /data') return '/data:\n' + (config ? ' debugger_ip.cfg\n' : '')
    if (cmd === 'ps') {
      const appRows = running ? '55 55 ' + run + '\n61 55 ' + target + '\n' : ''
      return 'PID GROUP COMMAND\n' + appRows + '62 62 sh -c ps\n'
    }
    assert.equal(cmd, 'ls ' + directory)
    return directory + ':\n' + target + '/\n'
  })
  return { session, sent }
}

test('Miwear only exposes the selected app and ends observation when it leaves the foreground', async t => {
  const { session, sent } = await mock(t, target, 'hap://' + target)
  const { inspector } = await startReleaseInspector(session, target)
  t.after(() => inspector.close())
  assert.deepEqual(sent, ['DOM.getDocument'])
  const scripts = inspector.events.read().entries.filter(e => e.method === 'Debugger.scriptParsed')
  assert.deepEqual(scripts.map(e => e.params.url), ['file://' + directory + '/' + target + '/app.js'])
  const closed = once(inspector.lifetime, 'abort')
  session.log.append({ text: 'quickapp_state_trans: ' + target + ': [forground]-->[toBG]' })
  await closed
  assert.equal(inspector.ready, false)
})

test('a matching app in the Miwear script list alone is insufficient', async t => {
  const { session } = await mock(t, target, 'hap://' + target + 'x')
  await assert.rejects(startReleaseInspector(session, target), /页面与所选应用不符/)
})

test('require explicit forwarding, a new app task and matching script URL before sending commands', async t => {
  const { session, sent } = await mock(t, target + 'x')
  await assert.rejects(startPreInspector({ ...session, status: () => ({ serial: 'emulator-5554' }) }, target),
    /端口/)
  await assert.rejects(startPreInspector(session, target), /脚本与所选应用不符/)
  assert.deepEqual(sent, [])
  await assert.rejects(startPreInspector(session, target), /已有 vapp/)
})

test('retain early events, match replies and detach on exit of the selected PRE thread', async t => {
  const { session, sent } = await mock(t)
  const { inspector, launch } = await startPreInspector(session, target)
  t.after(() => inspector.close())
  assert.equal(launch.task.thread, 61)
  assert(inspector.attachedTo(session, target))
  assert.deepEqual(inspector.events.read().entries.map(e => e.method),
    ['Runtime.executionContextCreated', 'Debugger.scriptParsed'])
  assert.deepEqual(await inspector.request('Runtime.getHeapUsage'), { usedSize: 12 })
  assert.deepEqual(sent, ['Runtime.getHeapUsage'])
  await assert.rejects(startPreInspector(session, target), /已有/)
  session.log.append({ text: prefix + 'App Closed - ' + target + 'x' })
  const waiting = assert.rejects(inspector.request('DOM.getDocument'), /应用已关闭/)
  session.log.append({ text: prefix + 'App Closed - ' + target })
  await waiting
  assert.equal(inspector.ready, false)
  assert(inspector.lifetime.aborted)
})
