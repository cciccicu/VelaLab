import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { Events } from '../events.mjs'
import { captureListings } from '../test/listing-fixture.mjs'
import { prepareInspector } from './broker.mjs'

test('do not overwrite an existing IDE config or delete a replacement', async t => {
  const home = await mkdtemp(path.join(tmpdir(), 'Inspector '))
  t.after(() => rm(home, { recursive: true, force: true }))
  const target = 'org.velalab.pulsepad'
  const file = '/tmp/quickapp_debug_cfg.json'
  let contents = 'other config'
  const session = {
    device: { home, image: { id: 'vela-watch-5.0' } },
    completed: new Promise(() => {}),
    status: () => ({}),
    async shell(cmd) {
      if (cmd === 'cat ' + file) return { stdout: contents }
      assert.equal(cmd, 'rm ' + file)
      contents = undefined
    },
    async push(local, dest) {
      assert.equal(dest, file)
      contents = await readFile(local, 'utf8')
    }
  }
  let truncated = true
  const staged = captureListings(session, cmd => {
    assert.equal(cmd, 'ls /tmp')
    if (truncated) return '/tmp:\n' + ' files'.repeat(600)
    return contents ? '/tmp:\n quickapp_debug_cfg.json\n' : '/tmp:\n'
  })
  await assert.rejects(prepareInspector(session, target), /缺少结尾/)
  assert.equal(staged.size, 0)
  assert.equal(contents, 'other config')
  truncated = false
  await assert.rejects(prepareInspector(session, target), /调试配置/)
  assert.equal(contents, 'other config')
  contents = undefined
  const first = await prepareInspector(session, target)
  t.after(() => first.close())
  const config = JSON.parse(contents)
  assert.equal(config.mqttHost, '10.0.2.2')
  assert.ok(config.mqttPort > 0)
  assert.match(config.device, /^vela_emulator_/)
  await assert.rejects(prepareInspector(session, target), /已有/)
  await first.close()
  assert.equal(contents, undefined)
  const second = await prepareInspector(session, target)
  assert.notEqual(JSON.parse(contents).device, config.device)
  contents = 'replacement'
  await second.close()
  assert.equal(contents, 'replacement')
})

test('reject unverified runtimes before preparing any device files', async () => {
  const session = {
    device: { image: { id: 'vela-pre-4.0' } },
    shell() { assert.fail('unexpected call') }
  }
  await assert.rejects(prepareInspector(session, 'org.velalab.pulsepad'), /镜像/)
})

test('a guest reset interrupts attach and never clears configuration in the next boot', async t => {
  const home = await mkdtemp(path.join(tmpdir(), 'Inspector interrupted '))
  t.after(() => rm(home, { recursive: true, force: true }))
  const guest = new AbortController()
  const session = {
    device: { home, image: { id: 'vela-watch-5.0' } },
    completed: new Promise(() => {}),
    guestLifetime: guest.signal,
    status: () => ({}),
    async push() {}
  }
  captureListings(session, () => '/tmp:\n')
  const inspector = await prepareInspector(session, 'org.velalab.pulsepad')
  const pending = assert.rejects(inspector.attached(), /interrupted/)
  guest.abort(new Error('interrupted'))
  await pending
  await inspector.close()
})

for (const [id, version] of [
  ['vela-miwear-watch-5.0', '20250716'],
  ['vela-miwear-watch-5.0', '20261106'],
  ['vela-miwear-watch-5.0-beta', '20260717']
]) {
  test(`${id} ${version} requires its own startup reader acknowledgement before launch`,
    t => checkMiwearStartup(t, id, version))
}

async function checkMiwearStartup(t, id, version) {
  const home = await mkdtemp(path.join(tmpdir(), 'Miwear startup '))
  t.after(() => rm(home, { recursive: true, force: true }))
  const log = new Events(16)
  const target = 'org.velalab.pulsepad'
  let config
  let pushes = 0
  const session = {
    device: { home, image: { id, version } },
    completed: new Promise(() => {}),
    status: () => ({}), log,
    async shell(cmd) {
      if (cmd === 'cat /tmp/quickapp_debug_cfg.json') return { stdout: config }
      assert.equal(cmd, 'rm /tmp/quickapp_debug_cfg.json')
      config = undefined
    },
    async push(local) {
      pushes++
      config = await readFile(local, 'utf8')
      log.append({ text: '[getMqttAddrFromFile:37] ide path ' + config + ' ' })
    }
  }
  captureListings(session, () => '/tmp:\n')
  log.append({ text: '[getMqttAddrFromFile:26] /tmp/quickapp_debug_cfg.json no exist' })
  const inspector = await prepareInspector(session, target, { timeout: 1000 })
  await inspector.close()
  assert.equal(config, undefined)
  await assert.rejects(prepareInspector(session, target), /启动时/)
  const failed = new Events(2)
  failed.append({ text: '[getMqttAddrFromFile:32] open /tmp/quickapp_debug_cfg.json failed' })
  await assert.rejects(prepareInspector({ ...session, log: failed }, target), /新会话/)
  failed.append({ text: 'another log message' })
  failed.append({ text: 'history has rotated' })
  await assert.rejects(prepareInspector({ ...session, log: failed }, target), /已被覆盖/)
  assert.equal(pushes, 1)
  const interrupted = new Events(2)
  await assert.rejects(prepareInspector({ ...session, log: interrupted,
    async push(local) {
      config = await readFile(local, 'utf8')
      interrupted.append({ text: '[getMqttAddrFromFile:32] open /tmp/quickapp_debug_cfg.json failed' })
    }
  }, target), /未读取/)
  assert.equal(config, undefined)
}
