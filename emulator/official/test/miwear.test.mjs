import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import test from 'node:test'
import { Events } from '../events.mjs'
import { generatedIcon, installReceipt, miwearApps, processFor, transition } from '../miwear.mjs'
import { captureListings } from './listing-fixture.mjs'

const pkg = 'org.velalab.pulsepad'
const stage = '/data/app/' + pkg + '.rpk'

test('match installer completion to the entire input path, preserving failures', () => {
  const receipt = text => installReceipt(text, stage, pkg)
  assert.equal(receipt(`executeInstall: rpk install: ${stage} ${pkg} success`), 'installed')
  assert.equal(receipt(`rpk_install_status: rpk file [${stage}] installed, cleanup it.`), 'installed')
  assert.equal(receipt(`rpk_install_status: rpk file [${stage}.old] installed`), undefined)
  assert.equal(receipt('installRpk: installation is running, please wait'), 'busy')
  assert.equal(receipt('uv_mq_read_cb: install prepare failed'), 'failed')
  assert.equal(receipt('rpk_install_status: rpk install failed'), 'failed')
})

test('query the selected package only and reject ambiguous process evidence', () => {
  const header = 'PID GROUP PRI POLICY TYPE COMMAND\n'
  const task = '  205 43 100 FIFO pthread ' + pkg + ' 0x0\n'
  assert.equal(processFor(header + task, pkg), 205)
  assert.equal(processFor(header + task, pkg + 'x'), null)
  assert.throws(() => processFor(header + task + task, pkg), /进程/)
  assert.throws(() => processFor('nsh: ps: not found', pkg), /进程/)
  assert.equal(transition('quickapp_state_trans: ' + pkg + ': [toFG]-->[forground]', pkg), 'forground')
  assert.equal(transition('quickapp_state_trans: ' + pkg + 'x: [toFG]-->[foreground]', pkg), undefined)
})

test('only preserve the exact icon generated and registered after the latest installation', () => {
  const log = new Events(16)
  const source = 'common/logo.png'
  const bin = 'common/logo.bin'
  const directory = '/data/app/' + pkg
  const previous = { target: pkg, manifest: { icon: '/' + source }, files: new Map([[source, {}]]) }
  const next = { files: new Map(previous.files) }
  const icon = (changes = []) => generatedIcon({ log }, directory, previous, next, changes)
  const install = { text: `rpk_install_status: rpk file [${stage}] installed, cleanup it.` }
  const write = { text: 'quickapp_make_icon_url: write bin file: ' + directory + '/' + bin }
  const register = { text: 'quickapp_register_app: app[PulsePad] icon: [' + directory + '/' + bin + ']' }
  log.append(write)
  log.append(register)
  assert.throws(icon, /生成与注册/)
  log.append(install)
  log.append(write)
  log.append({ text: register.text.replace(pkg, pkg + '2') })
  assert.throws(icon, /生成与注册/)
  log.append(register)
  assert.equal(icon(), bin)
  assert.throws(() => icon([source]), /全量/)
  next.files.set(bin, {})
  assert.throws(icon, /缓存路径/)
  next.files.delete(bin)
  log.append(install)
  assert.throws(icon, /生成与注册/)
})

test('a foreground or stopped log must agree with ps, even when the event precedes the reply', async () => {
  const log = new Events(20)
  let pid, delayExit = true
  const session = {
    device: { image: { id: 'vela-miwear-watch-5.0' }, home: tmpdir() },
    status: () => ({ serial: 'emulator-5554', installerMarker: 'rpk installer init done' }),
    log,
    async pull(file, local) {
      assert.equal(file, '/data/app/' + pkg + '/manifest.json')
      await writeFile(local, JSON.stringify({ package: pkg, versionName: '1.0', versionCode: 1 }))
    },
    async shell(cmd) {
      const starting = cmd === 'am start ' + pkg
      assert(starting || cmd === 'am stop ' + pkg)
      pid = starting || delayExit
      const state = starting ? 'forground' : 'stopped'
      log.append({ text: `quickapp_state_trans: ${pkg}: [current]-->[${state}]` })
      return { stdout: '', stderr: '' }
    }
  }
  captureListings(session, cmd => {
    if (cmd === 'ps') return 'PID COMMAND\n' + (pid ? ' 22 ' + pkg + '\n' : '')
    assert.equal(cmd, 'ls /data/app')
    return '/data/app:\n ' + pkg + '/\n'
  })
  const apps = await miwearApps(session)
  const pending = apps.start(pkg)
  await assert.rejects((await miwearApps(session)).uninstall(pkg), /进行中/)
  assert.deepEqual((await pending).task, { target: pkg, pid: 22, state: 'foreground' })
  assert.equal((await apps.start(pkg)).changed, false)
  await assert.rejects(apps.stop(pkg), /进程列表/)
  delayExit = false
  assert.equal((await apps.stop(pkg)).task, null)
})

test('wait for the installer independently of ADB, including a long-running session with rotated logs', async () => {
  const log = new Events(1)
  const status = { serial: 'emulator-5554', bootMarker: 'Boot completed' }
  const session = {
    device: { image: { id: 'vela-miwear-watch-5.0' } }, status: () => status, log
  }
  await assert.rejects(miwearApps(session, { timeout: 5 }), /超时/)
  const pending = miwearApps(session)
  status.installerMarker = 'quickapp_rpk_installer_init: rpk installer init done'
  log.append({ text: status.installerMarker })
  assert.equal((await pending).directory, '/data/app')
  log.append({ text: 'newer event' })
  assert.equal((await miwearApps(session)).session, session)
})

test('select separate Miwear 4.0 and 5.0 beta package directories and reject non-Miwear sessions', async () => {
  let directory = '/data/quickapp/app'
  const session = {
    device: { image: { id: 'vela-release-4.0' }, home: tmpdir() },
    status: () => ({ serial: 'emulator-5554', installerMarker: 'rpk installer init done' }),
    async pull(file, local) {
      assert.equal(file, directory + '/' + pkg + '/manifest.json')
      await writeFile(local, JSON.stringify({ package: pkg, versionCode: 1, versionName: '1.0' }))
    }
  }
  captureListings(session, cmd => {
    assert.equal(cmd, 'ls ' + directory)
    return directory + ':\n ' + pkg + '/\n'
  })
  const apps = await miwearApps(session)
  assert.equal((await apps.info(pkg)).path, directory + '/' + pkg)
  session.device.image.id = 'vela-miwear-watch-5.0-beta'
  directory = '/data/app'
  const beta = await miwearApps(session)
  assert.equal((await beta.info(pkg)).path, directory + '/' + pkg)
  assert.equal(beta.session.device.image.id, 'vela-miwear-watch-5.0-beta')
  session.device.image.id = 'vela-pre-4.0'
  await assert.rejects(miwearApps(session), /Miwear/)
})
