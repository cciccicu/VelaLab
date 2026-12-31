import assert from 'node:assert/strict'
import { hash } from 'node:crypto'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { changesBetween, diffAndReload, prepareDiff } from '../diff.mjs'
import { preApps } from '../pre.mjs'
import { captureListings } from './listing-fixture.mjs'

const entry = value => ({ getData: () => Buffer.from(value) })
const target = 'org.velalab.pulsepad'

function version(when, file) {
  const manifest = { package: target, versionCode: 1, packageInfo: { timeStamp: when } }
  const files = new Map([
    ['manifest.json', entry(JSON.stringify(manifest))],
    ['META-INF/CERT', entry('full' + when)],
    ['pages/index/index.js', entry(file)]
  ])
  return { manifest, target, files }
}

function fixture() {
  const previous = version('a', 'PulsePad')
  const current = version('b', 'TapPad')
  const patch = version('b', 'TapPad')
  patch.files.set('META-INF/CERT', entry('diff'))
  return { previous, current, patch }
}

test('an update may have its own signature and build time, but needs matching payloads', () => {
  const { previous, current, patch } = fixture()
  assert.deepEqual(changesBetween(previous, current, patch), ['pages/index/index.js'])
  patch.files.set('pages/index/index.js', entry('other'))
  assert.throws(() => changesBetween(previous, current, patch), /不一致/)
  patch.files.delete('pages/index/index.js')
  assert.throws(() => changesBetween(previous, current, patch), /缺少/)
})

test('refuse incomplete deletions, changed settings and unrelated diffs', () => {
  const { previous, current, patch } = fixture()
  const compare = () => changesBetween(previous, current, patch)
  previous.files.set('old.js', entry('obsolete'))
  assert.throws(compare, /删除/)
  previous.files.delete('old.js')
  patch.target = 'org.other.app'
  assert.throws(compare, /包名/)
  patch.target = target
  current.manifest.versionCode = 2
  assert.throws(compare, /配置/)
})

test('a skipped build or a second watcher cannot stop the app', async () => {
  const apps = {
    session: { device: { image: { id: 'vela-watch-5.0' } } },
    stop() { assert.fail('stopped before preflight') }
  }
  const first = { root: 'a', revision: 1, file: 'first' }
  const next = { root: 'a', revision: 3, base: 2, file: 'third', diff: 'patch' }
  await assert.rejects(diffAndReload(apps, first, next), /相邻/)
  await assert.rejects(diffAndReload(apps, first, { ...next, base: 1, root: 'other' }), /相邻/)
})

for (const [id, root, other] of [
  ['vela-release-4.0', '/data/quickapp/app', '/data/app'],
  ['vela-miwear-watch-5.0-beta', '/data/app', '/data/quickapp/app']
]) {
  test(`stage ${id} patches under the selected app root and reject an unrelated directory`,
    t => checkRoot(t, id, root, other))
}

async function deployment(t, id, root) {
  const home = await mkdtemp(path.join(tmpdir(), 'diff-'))
  t.after(() => rm(home, { recursive: true, force: true }))
  const versions = fixture()
  for (const name of Object.keys(versions)) await writeFile(path.join(home, name), name)
  const first = { root: home, revision: 1, file: path.join(home, 'previous') }
  const next = { root: home, revision: 2, base: 1, file: path.join(home, 'current'), diff: path.join(home, 'patch') }
  first.fullSha256 = hash('sha256', 'previous')
  next.fullSha256 = hash('sha256', 'current')
  next.diffSha256 = hash('sha256', 'patch')
  let current = versions.previous, stage
  const installed = root + '/' + target
  class Archive {
    constructor(bytes) { this.files = versions[bytes.toString()].files }
    getEntries() {
      return Array.from(this.files, ([entryName, item]) => ({ entryName, ...item, header: { attr: 0 } }))
    }
  }
  const session = {
    device: { image: { id }, home },
    status: () => ({ serial: 'emulator-5554' }),
    kit: { fromController: () => Archive },
    async pull(remote, local) {
      if (remote === installed + '/manifest.json') return writeFile(local, current.files.get('manifest.json').getData())
      assert.equal(remote, root + '/' + target)
      for (const [name, file] of current.files) {
        const out = path.join(local, name)
        await mkdir(path.dirname(out), { recursive: true })
        await writeFile(out, file.getData())
      }
    },
    async push(local, remote) {
      assert.equal(await readFile(local, 'utf8'), 'patch')
      assert.equal(path.posix.dirname(remote), root)
      assert.match(path.posix.basename(remote), /^velalab-[\da-f-]+\.diff\.rpk$/)
      stage = remote
    },
    async shell(command) {
      if (command === 'unzip -o ' + stage + ' -d ' + installed) current = versions.patch
      else if (command === 'rm -r ' + installed) current = null
      else assert.equal(command, 'rm ' + stage)
      return { stdout: '', stderr: '' }
    }
  }
  return { session, first, next, installed, get stage() { return stage }, get current() { return current } }
}

async function checkRoot(t, id, root, other) {
  const device = await deployment(t, id, root)
  const { session, first, next } = device
  let installed = other + '/' + target
  const apps = { session, async info() { return { path: installed } } }
  // Both archives have a manifest and the same page. Only their original
  // receipts distinguish the two separately signed CERT entries.
  await assert.rejects(diffAndReload(apps, first, { ...next, diff: next.file }), /差异包不符/)
  await assert.rejects(diffAndReload(apps, first, { ...next, file: next.diff }), /完整包不符/)
  await assert.rejects(diffAndReload(apps, { ...first, file: next.file }, next), /完整包不符/)
  await assert.rejects(diffAndReload(apps, { ...first, diff: next.diff }, next), /缺少/)
  // A valid digest from a different build cannot nominate a certificate
  // for the baseline. Its content must also match the complete package.
  await assert.rejects(diffAndReload(apps, {
    ...first, diff: next.diff, diffSha256: next.diffSha256
  }, next), /差异文件与完整包不一致/)
  await assert.rejects(prepareDiff(apps, first, next), /安装目录/)
  installed = device.installed
  const verified = await prepareDiff(apps, first, next)
  assert.equal(device.stage, undefined)
  assert.deepEqual((await verified.apply()).changes, ['pages/index/index.js'])
}

test('PRE refuses both live JS and leftover vapp, then deploys only while stopped', async t => {
  const root = '/data/quickapp/app'
  const device = await deployment(t, 'vela-pre-4.0', root)
  const { session, first, next } = device
  const apps = preApps(session)
  const wrapper = '55 55 100 FIFO Task vapp app/' + target + '\n'
  let tasks = wrapper + '61 55 100 FIFO pthread ' + target + '\n'
  const captures = captureListings(session, command => {
    if (command === 'ps') return 'PID GROUP PRI POLICY TYPE COMMAND\n' + tasks + '62 62 100 FIFO Task sh -c ps\n'
    assert.equal(command, 'ls ' + root)
    return root + ':\n' + (device.current ? target + '/\n' : '')
  })
  await assert.rejects(diffAndReload(apps, first, next), /完全停止/)
  await assert.rejects(apps.update(first, next), /任务仍存在/)
  tasks = wrapper
  await assert.rejects(apps.update(first, next), /任务仍存在/)
  assert.equal(device.stage, undefined)
  tasks = ''
  const update = apps.update(first, next)
  await assert.rejects(preApps(session).start(target), /进行中/)
  assert.equal((await update).revision, 2)
  await assert.rejects(apps.uninstall(next.file), /CERT/)
  await assert.rejects(apps.uninstallBuild({ ...next, diff: first.file }), /差异包不符/)
  assert(device.current)
  assert.equal((await apps.uninstallBuild(next)).target, target)
  assert.equal(device.current, null)
  assert.equal(captures.size, 0)
})

test('a failed reload keeps only previously confirmed steps and never repeats them', async t => {
  const device = await deployment(t, 'vela-watch-5.0', '/data/app')
  const { session, installed, first, next } = device
  const stop = { target, changed: true, task: null }
  const calls = []
  const upload = new Error('upload failed')
  const launch = new Error('launch failed')
  const apps = {
    session,
    async info() { return { path: installed } },
    async stop() { calls.push('stop'); return stop },
    async start() { calls.push('start'); throw launch }
  }
  const push = session.push
  session.push = async () => { calls.push('push'); throw upload }
  await assert.rejects(diffAndReload(apps, first, next), error => {
    assert.equal(error.cause, upload)
    assert.equal(error.stop, stop)
    assert(!('diff' in error))
    return true
  })
  assert.deepEqual(calls, ['stop', 'push'])

  session.push = push
  calls.length = 0
  await assert.rejects(diffAndReload(apps, first, next), error => {
    assert.equal(error.cause, launch)
    assert.equal(error.stop, stop)
    assert.equal(error.diff.revision, next.revision)
    assert.equal(error.diff.target, target)
    return true
  })
  assert.deepEqual(calls, ['stop', 'start'])
})
