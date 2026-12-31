import assert from 'node:assert/strict'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { Events } from '../events.mjs'
import { preApps, preProcess } from '../pre.mjs'
import { captureListings } from './listing-fixture.mjs'

const pkg = 'org.velalab.exitprobe'
const directory = '/data/quickapp/app'
const root = directory + '/' + pkg
const manifest = JSON.stringify({ package: pkg, versionName: '1.0', versionCode: 1 })
const header = 'PID GROUP PRI POLICY TYPE COMMAND\n'
const wrapper = '55 55 100 FIFO Task vapp app/' + pkg + '\n'
const worker = '61 55 100 FIFO pthread ' + pkg + ' 0x0\n'
const here = '62 62 100 FIFO Task sh -c ps\n'
const active = { target: pkg, pid: 55, thread: 61 }

test('match both the PRE vapp task and its own JS thread, rejecting ambiguous evidence', () => {
  const parse = data => preProcess(header + data + here, pkg)
  assert.deepEqual(parse(wrapper + worker), { occupied: true, task: active })
  assert.deepEqual(parse(wrapper.replace(pkg, pkg + 'x')), { task: null, occupied: true })
  assert.deepEqual(parse(''), { task: null, occupied: false })
  assert.deepEqual(parse(wrapper).task, { target: pkg, pid: 55, thread: undefined })
  for (const orphan of [worker, wrapper + worker + worker, wrapper + worker.replace('61 55', '61 57')]) {
    assert.throws(() => parse(orphan), /任务组/)
  }
  assert.throws(() => preProcess('ps unavailable', pkg), /进程列表/)
})

async function device(t) {
  const home = await mkdtemp(path.join(tmpdir(), 'pre-apps-'))
  t.after(() => rm(home, { recursive: true, force: true }))
  const log = new Events(20)
  const session = {
    log, commands: [], tasks: '', status: () => ({ serial: 'emulator-5554' }),
    device: { image: { id: 'vela-pre-4.0' }, home },
    kit: {
      fromController: () => class {
        getEntries() {
          return [{ entryName: 'manifest.json', header: { attr: 0 }, getData: () => Buffer.from(manifest) }]
        }
      }
    },
    async push(file, remote) {
      assert.equal(await readFile(file, 'utf8'), 'package')
      assert.match(remote, /^\/data\/quickapp\/app\/velalab-[\da-f-]+\.rpk$/)
      this.remote = remote
    },
    async shell(cmd) {
      this.commands.push(cmd)
      let stdout = ''
      if (cmd === 'vapp app/' + pkg + ' &') {
        this.tasks = wrapper + worker
        stdout = 'vapp [55:100]\n'
        log.append({ text: '[61] [ap] [AIOTJS] Launching App - hap://app/' + pkg + ' ...' })
        log.append({ text: '[42] [ap] [AIOTJS] App Closed - ' + pkg })
        log.append({ text: '[61] [ap] [AIOTJS] wait show_event_sem_ OK' })
      } else if (cmd === 'unzip -o ' + this.remote + ' -d ' + root) {
        this.installed = true
      } else if (cmd === 'rm -r ' + root) {
        this.installed = false
      } else {
        assert(['mkdir ' + root, 'rm ' + this.remote].includes(cmd))
      }
      return { stdout, stderr: '' }
    },
    async pull(source, file) {
      assert(this.installed)
      if (source === root + '/manifest.json') return writeFile(file, manifest)
      assert.equal(source, root)
      await mkdir(file)
      await writeFile(path.join(file, 'manifest.json'), this.replacement ?? manifest)
      if (this.unknown) await writeFile(path.join(file, 'unknown'), 'other')
    }
  }
  const captures = captureListings(session, cmd => {
    if (cmd === 'ps') return header + session.tasks + here
    assert.equal(cmd, 'ls ' + directory)
    return directory + ':\n' + (session.installed ? pkg + '/\n' : '')
  })
  t.after(() => assert.equal(captures.size, 0))
  const file = path.join(home, 'example.rpk')
  await writeFile(file, 'package')
  return { session, file, apps: preApps(session) }
}

test('verify original files before directory removal and reject running or unknown content', async t => {
  const { apps, session, file } = await device(t)
  assert.equal((await apps.install(file)).files, 1)
  assert.equal((await apps.info(pkg)).versionCode, 1)
  await assert.rejects(apps.install(file), /已存在/)
  session.tasks = wrapper
  await assert.rejects(apps.uninstall(file), /请先退出/)
  session.tasks = ''
  session.unknown = true
  await assert.rejects(apps.uninstall(file), /未知文件/)
  session.unknown = false
  session.replacement = 'old'
  await assert.rejects(apps.uninstall(file), /不一致/)
  session.replacement = undefined
  assert(!session.commands.includes('rm -r ' + root))
  assert.equal((await apps.uninstall(file)).target, pkg)
  assert.equal(await apps.info(pkg), null)
})

test('launch once and report an orphaned UI wrapper independently of JS termination', async t => {
  const { apps, session, file } = await device(t)
  session.installed = true
  const closed = { text: '[61] [ap] [AIOTJS] App Closed - ' + pkg }
  session.log.append(closed)
  session.tasks = wrapper.replace(pkg, pkg + 'x')
  await assert.rejects(apps.start(pkg), /已有 vapp/)
  session.tasks = ''
  const first = apps.start(pkg)
  await assert.rejects(preApps(session).start(pkg), /进行中/)
  assert.deepEqual((await first).task, active)
  assert.equal((await apps.start(pkg)).changed, false)
  await assert.rejects(apps.requestExit(pkg), /需要应用/)
  await assert.rejects(apps.requestExit(pkg, () => {}, { timeout: 40 }), /超时|timeout/)
  let taps = 0
  const receipt = await apps.requestExit(pkg, async () => {
    taps++
    session.tasks = wrapper
    session.log.append(closed)
  })
  assert.equal(taps, 1)
  assert.equal(receipt.status, 'wrapper-remains')
  assert.equal(receipt.task.pid, active.pid)
  await assert.rejects(apps.uninstall(file), /请先退出/)
  await assert.rejects(apps.start(pkg), /已有 vapp/)
  assert.deepEqual(session.commands, ['vapp app/' + pkg + ' &'])
})

test('only a missing wrapper and JS thread count as a confirmed exit', async t => {
  const { apps, session } = await device(t)
  session.tasks = wrapper + worker
  const result = await apps.requestExit(pkg, async () => {
    session.tasks = ''
    session.log.append({ text: '[61] [ap] [AIOTJS] App Closed - ' + pkg })
  })
  assert.equal(result.status, 'exited')
  assert.equal(result.task, null)
  assert.equal((await apps.requestExit(pkg, assert.fail)).status, 'not-running')
})
