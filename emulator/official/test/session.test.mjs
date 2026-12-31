import assert from 'node:assert/strict'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { host } from '../host.mjs'
import { launchOptions, registration, runtimeSettings } from '../runtime.mjs'
import { launch, waitForGuest } from '../session.mjs'

async function sandbox(t) {
  const home = await mkdtemp(path.join(tmpdir(), 'official home '))
  t.after(() => rm(home, { recursive: true, force: true }))
  const runtime = { id: host().id, version: '0.1.0', directory: home }
  return { home, name: 'test', image: { id: 'vela-watch-5.0' }, id: 'test-id', runtime }
}

test('reject a foreign session even if its display name is identical', async t => {
  const device = await sandbox(t)
  const kit = { fromController: () => JSON }
  const dir = path.join(device.home, 'run', 'avd', 'running')
  const file = path.join(dir, 'pid_12.ini')
  await mkdir(dir, { recursive: true })
  const info = {
    'avd.name': device.name, 'avd.dir': path.join(device.home, '.vela', 'vvd', 'test.vvd'), 'port.serial': '5554'
  }
  await writeFile(file, JSON.stringify(info))
  assert.deepEqual(await registration(kit, device, 12, file), info)
  await assert.rejects(registration(kit, device, 12, file, '39971'), /端口转发/)
  const forwarded = { ...info, cmdline: '"-network-user-mode-options" "hostfwd=tcp:127.0.0.1:39971-10.0.2.15:101"' }
  await writeFile(file, JSON.stringify(forwarded))
  assert.deepEqual(await registration(kit, device, 12, file, '39971'), forwarded)
  await assert.rejects(registration(kit, device, 12, file, '39972'), /端口转发/)
  await assert.rejects(registration(kit, device, 12, path.join(dir, 'config.ini')), /进程/)
  await writeFile(file, JSON.stringify({ ...info, 'avd.dir': dir }))
  await assert.rejects(registration(kit, device, 12, file), /设备/)
  await writeFile(file, JSON.stringify({ ...info, 'port.serial': 'oops' }))
  await assert.rejects(registration(kit, device, 12, file), /序列号/)
})

test('failure before the emulator starts releases the VVD lock and never selects a PATH adb', async t => {
  const device = await sandbox(t)
  let releases = 0
  const store = {
    kit: { adb: path.join(device.home, 'missing-adb') },
    async acquire() {
      return { device, unlock: () => { releases++ } }
    }
  }
  await assert.rejects(launch(store, device), { code: 'ENOENT' })
  assert.equal(releases, 1)
  await assert.rejects(launch(store, device, { legacyInspector: true }), /仅 4.0/)
  assert.equal(releases, 2)
  device.runtime.version = '0.3.0'
  await assert.rejects(launch(store, device), /未适配官方运行程序/)
  assert.equal(releases, 3)
  device.image.id = 'unknown'
  await assert.rejects(launch(store, device), /镜像/)
  assert.equal(releases, 4)
})

test('the runtime descriptor controls the SDK CPU arguments, independent of the image', () => {
  const select = version => runtimeSettings({ id: host().id, version })
  assert(!launchOptions('watch', select('0.1.0')).includes('-smp'))
  const newer = select('0.2.0')
  assert.equal(newer.cores, 2)
  assert.deepEqual(launchOptions('watch', newer).slice(-2), ['-smp', '2'])
  assert.throws(() => runtimeSettings({ id: 'another-host', version: '0.2.0' }), /未适配/)
})

for (const [image, fault] of [
  ['vela-watch-5.0', 'no formatting: cpu_soft_reset(assert)'],
  ['vela-miwear-watch-5.0', '[12/30 13:53:59] [40] [ap] dump_assert_info: Assertion failed : at file: source.c'],
  ['vela-miwear-watch-5.0', '[12/30 15:21:59] [ 7] [ap] no formatting: cpu_soft_reset(reboot)']
]) {
  test(`${image} distinguishes startup and guest failure (${fault})`, {
    skip: !host().posix && '此夹具用可执行脚本模拟 SDK 启动器和 ADB'
  }, async t => {
    const device = await sandbox(t)
    device.image.id = image
    const writeProgram = async (name, source) => {
      const file = path.join(device.home, name)
      await writeFile(file, '#!/usr/bin/env node\n' + source, { mode: 0o700 })
      return file
    }
    const adb = await writeProgram('adb.cjs', `
      if (process.argv.includes('nodaemon')) {
        console.error('Event loop starting')
        setInterval(() => {}, 10000)
      } else if (process.argv.at(-1) === 'uname -a') {
        console.log('NuttX test')
      } else if (process.argv.at(-1) === 'shell') {
        setInterval(() => {}, 10000)
      } else if (process.argv.at(-1) === 'poweroff') {
        require('node:fs').writeFileSync(process.env.HOME + '/off', '')
        console.error('error: closed')
        process.exitCode = 1
      }
    `)
    device.runtime.executable = await writeProgram('host.cjs', `
      const fs = require('node:fs')
      const dir = process.env.XDG_RUNTIME_DIR + '/avd/running'
      const file = dir + '/pid_' + process.pid + '.ini'
      fs.mkdirSync(dir, { recursive: true })
      console.log('INFO | Advertising in: ' + file)
      console.log('no formatting: cpu_soft_reset(reboot)')
      console.log('[12/30 15:21:59] [ 7] [ap] no formatting: cpu_soft_reset(reboot)')
      console.log('[12/30 15:22:43] [48] [ap] [qapp] quickapp_rpk_installer_init: setup failed')
      fs.watch(process.env.HOME, (_, name) => {
        if (name === 'installer') {
          console.log('[12/30 15:21:59] [94] [ap] [quickapp] no formatting: cpu_soft_reset(reboot)')
          console.log('[12/30 15:22:44] [48] [ap] [qapp] quickapp_rpk_installer_init: rpk installer init done')
        }
        if (name === 'fault') {
          console.log(${JSON.stringify(fault)})
          console.log('INFO | Boot completed')
          console.log('quickapp_rpk_installer_init: rpk installer init done')
        }
        if (name === 'off') setTimeout(() => process.exit(0), 200)
      })
      setTimeout(() => {
        fs.writeFileSync(file, JSON.stringify({
          'avd.name': 'test', 'avd.dir': process.env.ANDROID_AVD_HOME + '/test.vvd', 'port.serial': '5554'
        }))
        console.log('INFO | Boot completed')
      }, 100)
    `)
    const store = {
      kit: { adb, fromController: () => JSON },
      async acquire() { return { device, unlock() {} } }
    }
    const run = await launch(store, device)
    t.after(() => run.kill())
    const result = await run.ready()
    assert.equal(result.version, 'NuttX test')
    assert.equal(result.installerMarker, undefined)
    const after = run.log.cursor
    await writeFile(path.join(device.home, 'installer'), '')
    await run.log.wait(({ text }) => text.includes('rpk installer init done'), { after })
    assert.equal(!!run.status().installerMarker, image.includes('miwear'))
    assert.equal(run.status().guestFailure, undefined)
    const beforeFault = run.log.cursor
    const terminal = run.terminal()
    const closed = new Promise(resolve => terminal.once('close', (_, signal) => resolve(signal)))
    const pending = assert.rejects(waitForGuest(run, ({ text }) => text.includes('Boot completed')), /来宾系统中断/)
    await writeFile(path.join(device.home, 'fault'), '')
    await pending
    assert.equal(await closed, 'SIGTERM')
    assert.match(run.status().guestFailure, /Assertion failed|cpu_soft_reset/)
    await run.log.wait(({ text }) => text.includes('Boot completed'), { after: beforeFault })
    await assert.rejects(run.ready(), /来宾系统中断/)
    assert.throws(() => run.shell('ps'), /来宾系统中断/)
    assert.throws(() => run.terminal(), /来宾系统中断/)
    const receipt = await run.poweroff()
    assert.equal(receipt.code, 0)
    assert.equal(receipt.transportError, 'error: closed')
    assert.equal(run.status().adbServer, false)
  })
}
