import assert from 'node:assert/strict'
import { hash } from 'node:crypto'
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { installedManifest, packageName, pushBytes, readBuildRpk, readRpk, verifyInstalled } from '../rpk.mjs'

const pkg = 'org.velalab.pulsepad'

test('a package identifier must be safe both as an NSH argument and as a directory name', () => {
  assert.equal(packageName(pkg), pkg)
  for (const value of [null, 0, '', '..', 'a.b/c', 'a..b', 'a.b\n', 'a.b c', 'a.b;echo', 'a.$c', 'a.b*']) {
    assert.throws(() => packageName(value))
  }
})

async function sandbox(t) {
  const home = await mkdtemp(path.join(tmpdir(), 'official rpk '))
  t.after(() => rm(home, { recursive: true, force: true }))
  const file = path.join(home, 'out.rpk')
  await writeFile(file, 'first')
  return { file, home }
}

function kit(...entries) {
  class Zip {
    getEntries() {
      return entries.map(entryName => ({
        entryName, isDirectory: entryName.endsWith('/'), header: { attr: 0 },
        getData: () => Buffer.from(JSON.stringify({ package: pkg }))
      }))
    }
  }
  return { fromController: () => Zip }
}

test('a full build receipt binds the exact bytes and cannot describe a patch', async t => {
  const { file } = await sandbox(t)
  const build = { file, fullSha256: hash('sha256', 'first') }
  const fake = kit('app.js', 'manifest.json')
  const full = await readBuildRpk(fake, build)
  await assert.rejects(readBuildRpk(fake, build, { diffFor: pkg }), /缺少/)
  await writeFile(file, 'replacement')
  await assert.rejects(readBuildRpk(fake, build), /完整包不符/)
  assert.equal(full.bytes.toString(), 'first')
})

test('validate full and partial bundles before touching the device', async t => {
  const { file } = await sandbox(t)
  for (const unsafe of ['../outside', '/data/foo', 'a/../b', 'a\\b', 'x:y', 'a//b', 'manifest.json']) {
    await assert.rejects(readRpk(kit('manifest.json', unsafe), file), /条目/)
  }
  await assert.rejects(readRpk(kit('page.js'), file))
  const build = { diff: file, diffSha256: hash('sha256', 'first') }
  await assert.rejects(readBuildRpk(kit('manifest.json'), build, { diffFor: 'com.other.app' }), /不一致/)
  const diff = await readBuildRpk(kit('pages/', 'pages/page.js'), build, { diffFor: pkg })
  assert.equal(diff.target, pkg)
  assert.deepEqual([...diff.files.keys()], ['pages/page.js'])
})

test('push uses the inspected bytes even when the compiler replaces its output', async t => {
  const { home, file } = await sandbox(t)
  const bundle = await readRpk(kit('manifest.json', 'app.js'), file)
  await writeFile(file, 'second')
  const session = {
    device: { home },
    async push(local, destination) {
      assert.equal(await readFile(local, 'utf8'), 'first')
      assert.equal(destination, '/tmp/known.rpk')
      throw new Error('disconnected')
    }
  }
  await assert.rejects(pushBytes(session, bundle.bytes, '/tmp/known.rpk'), /disconnected/)
  assert.deepEqual(await readdir(home), ['out.rpk'])
  assert.equal(await readFile(file, 'utf8'), 'second')
})

test('read the complete installed manifest over ADB, checking identity and cleaning up even on failure', async t => {
  const { home } = await sandbox(t)
  const metadata = { description: 'long'.repeat(220), package: pkg, versionName: '1.0', versionCode: 1 }
  const session = {
    device: { home },
    async pull(file, local) {
      assert.equal(file, '/data/app/' + pkg + '/manifest.json')
      await writeFile(local, JSON.stringify(metadata))
    }
  }
  assert.deepEqual(await installedManifest(session, '/data/app', pkg), {
    target: pkg, path: '/data/app/' + pkg, version: '1.0', versionCode: 1
  })
  metadata.package = 'com.other.app'
  await assert.rejects(installedManifest(session, '/data/app', pkg), /包名/)
  assert.deepEqual(await readdir(home), ['out.rpk'])
})

test('check complete installation contents, including exact patch metadata and unexpected files', async t => {
  const { home } = await sandbox(t)
  const entry = data => ({ getData: () => Buffer.from(data) })
  const installed = { 'META-INF/CERT': 'complete', 'pages/index.js': 'ok' }
  const full = { files: new Map(Object.entries(installed).map(([key, value]) => [key, entry(value)])) }
  const folder = '/data/quickapp/app/' + pkg
  const session = {
    device: { home },
    async pull(remote, local) {
      assert.equal(remote, folder)
      for (const [key, value] of Object.entries(installed)) {
        const file = path.join(local, key)
        await mkdir(path.dirname(file), { recursive: true })
        await writeFile(file, value)
      }
    }
  }
  const check = alternate => verifyInstalled(session, folder, full, alternate)
  await check()
  const preserve = name => verifyInstalled(session, folder, full, undefined, name)
  await assert.rejects(preserve('pages/index.js'), /跳过/)
  await assert.rejects(preserve('common/logo.bin'), /缺少/)
  installed['common/logo.bin'] = 'generated'
  await assert.rejects(check(), /未知/)
  assert.deepEqual(await preserve('common/logo.bin'), Buffer.from('generated'))
  installed['other.bin'] = 'unknown'
  await assert.rejects(preserve('common/logo.bin'), /未知/)
  delete installed['other.bin']
  delete installed['common/logo.bin']
  installed['META-INF/CERT'] = 'partial'
  await assert.rejects(check(), /不一致/)
  await assert.rejects(check(entry('other')), /不一致/)
  await check(entry('partial'))
  installed['META-INF/CERT'] = 'complete'
  installed['pages/index.js'] = 'wrong'
  await assert.rejects(check(entry('wrong')), /不一致/)
  delete installed['pages/index.js']
  await assert.rejects(check(), /缺失/)
  installed['other.js'] = 'ok'
  await assert.rejects(check(), /未知/)
  assert.deepEqual(await readdir(home), ['out.rpk'])
})
