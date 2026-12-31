import assert from 'node:assert/strict'
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { catalog, release } from '../catalog.mjs'
import { host } from '../host.mjs'
import { discoverSdk, installedParts, installPart } from '../sdk.mjs'

async function sandbox(t) {
  const root = await mkdtemp(path.join(tmpdir(), 'official SDK '))
  t.after(() => rm(root, { recursive: true, force: true }))
  return root
}

test('platform, image, build and beta are exact choices', () => {
  const keys = new Set()
  for (const part of catalog) {
    keys.add(`${part.id}@${part.version}`)
    assert.match(part.sha256, /^[a-f0-9]{64}$/)
    assert.ok(part.bytes > 0)
    assert.equal(release(part.id, part.version), part)
    assert.ok(Object.isFrozen(part))
  }
  assert.equal(keys.size, catalog.length)
  assert.equal(host('win32', 'x64').id, 'windows-x86_64')
  assert.throws(() => host('win32', 'arm64'))
  assert.throws(() => release('vela-miwear-watch-5.0', '20260717'))
  assert.throws(() => release('vela-watch-5.0'))
  assert.match(release('vela-miwear-watch-5.0-beta', '20260717').url,
    /\/vela-miwear-watch-5\.0-beta\/20260717\/vela-miwear-watch-5\.0-beta\.zip$/)
})

test('discovery leaves IDE versions intact and does not infer an image build', async t => {
  const root = await sandbox(t)
  const sdk = path.join(root, '.vela', 'sdk')
  assert.deepEqual((await discoverSdk(sdk)).parts, [])
  assert.deepEqual(await readdir(root), [])
  const emulator = path.join(sdk, 'emulator', 'windows-x86_64')
  const image = path.join(sdk, 'system-images', 'vela-watch-5.0')
  await mkdir(emulator, { recursive: true })
  await mkdir(image, { recursive: true })
  const versions = JSON.stringify({ emulator: '0.1.0', 'system-images': '20250716' })
  await writeFile(path.join(sdk, 'versions.json'), versions)
  await writeFile(path.join(emulator, 'source.properties'), 'Pkg.BuildId=20241222\r\n')
  await writeFile(path.join(emulator, 'emulator.exe'), 'placeholder')
  await writeFile(path.join(image, 'nuttx'), 'placeholder')
  const { parts: [runtime, watch] } = await discoverSdk(sdk)
  assert.equal(runtime.version, '0.1.0')
  assert.equal(runtime.buildId, '20241222')
  assert.deepEqual(runtime.missing, [])
  assert.equal(watch.version, undefined)
  assert.deepEqual(watch.missing, ['vela_data.bin', 'vela_system.bin', 'coredump.core'])
  assert.equal(await readFile(path.join(sdk, 'versions.json'), 'utf8'), versions)
  await writeFile(path.join(sdk, 'versions.json'), '{')
  const partial = await discoverSdk(sdk)
  assert.match(partial.metadataError, /versions.json/)
  assert.equal(partial.parts.length, 2)
  assert.equal(partial.parts[0].version, undefined)
})

test('untrusted or truncated local zip never publishes a package', async t => {
  const root = await sandbox(t)
  const source = path.join(root, 'explicit.zip')
  const part = release('modem_simulator', '0.0.3')
  for (const length of [16, part.bytes]) {
    await writeFile(source, Buffer.alloc(length))
    await assert.rejects(installPart(root, part.id, part.version, { archive: source }),
      length === 16 ? /长度不符/ : /SHA-256/)
    assert.equal((await readFile(source)).length, length)
    assert.deepEqual(await installedParts(root), [])
    assert.deepEqual(await readdir(path.join(root, 'packages', part.id)), [])
  }
})

test('a damaged installation is reported, not replaced from the network', async t => {
  const root = await sandbox(t)
  const part = release('vela-watch-5.0', '20250716')
  const folder = path.join(root, 'packages', part.id, part.version)
  await mkdir(folder, { recursive: true })
  await writeFile(path.join(folder, '.velalab-official.json'), JSON.stringify(part))
  const [cached] = await installedParts(root)
  assert.ok(cached.missing.includes('nuttx'))
  await assert.rejects(installPart(root, part.id, part.version), /缺少 nuttx/)
})

test('selecting the wrong npm package is rejected without running it', async t => {
  const { loadToolkit } = await import('../toolkit.mjs')
  const root = await sandbox(t)
  await writeFile(path.join(root, 'package.json'), '{"name":"aiot-toolkit","version":"1.0.0"}')
  assert.throws(() => loadToolkit(root), /2\.0\.5/)
})

test('both x64 platforms have separate archives for both host revisions', () => {
  for (const version of ['0.1.0', '0.2.0']) {
    const linux = release(host('linux', 'x64').id, version)
    const windows = release(host('win32', 'x64').id, version)
    assert.notEqual(linux.sha256, windows.sha256)
    assert.equal(windows.url.split('/').at(-1), 'windows-x86_64.zip')
  }
})
