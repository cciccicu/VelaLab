import assert from 'node:assert/strict'
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { host } from '../host.mjs'
import { profile, screenFor } from '../profile.mjs'
import { listIdeVvds, VvdStore } from '../vvd.mjs'

const band = { width: 336, height: 480, shape: 'rect', density: 340, radius: 40, flavor: 'band' }

test('bind each selected image to its manager, debugger, boot evidence and package root', () => {
  for (const [id, manager, inspector] of [
    ['vela-pre-4.0', 'vapp', 'direct'],
    ['vela-release-4.0', 'xms', 'direct'],
    ['vela-watch-5.0', 'ams', 'mqtt'],
    ['vela-miwear-watch-5.0', 'xms', 'mqtt'],
    ['vela-miwear-watch-5.0-beta', 'xms', 'mqtt']
  ]) {
    const image = profile(id)
    assert.equal(image.manager, manager)
    assert.equal(image.inspector, inspector)
    assert.equal(image.appDir, inspector === 'direct' ? '/data/quickapp/app' : '/data/app')
    assert.equal(image.boot.test('Boot completed'), manager !== 'vapp')
    assert.equal(image.boot.test('NSH'), manager === 'vapp')
    assert(Object.isFrozen(image))
  }
})

test('custom LCD constraints are checked before creating a device', () => {
  for (const change of [{ width: 100 }, { height: 800 }, { density: 333 }, { flavor: 'pad' },
    { shape: 'circle', radius: 0 }, { radius: 169 }, { radius: -1 }, { shape: 'pill-shaped' }]) {
    assert.throws(() => screenFor('vela-watch-5.0', { ...band, ...change }))
  }
  assert.throws(() => profile('unknown'))
  assert.equal(profile('vela-miwear-watch-5.0-beta').experimental, true)
  for (const id of ['vela-release-4.0', 'vela-miwear-watch-5.0', 'vela-miwear-watch-5.0-beta']) {
    assert.equal(screenFor(id).width, 466)
    assert.throws(() => screenFor(id, band), /Miwear/)
  }
  const pill = { width: 212, height: 520, shape: 'pill-shaped', flavor: 'band' }
  assert.equal(screenFor('vela-pre-4.0', pill).width, 212)
})

async function sandbox(t) {
  const root = await mkdtemp(path.join(tmpdir(), 'official VVD '))
  t.after(() => rm(root, { recursive: true, force: true }))
  // Test storage/identity separately from the Toolkit's INI codecs.
  const kit = { assets: root, fromController: () => JSON }
  const store = new VvdStore(kit, root)
  await writeFile(path.join(root, 'avdConfigIni.json'), '{"hw.cpu.arch":"arm","skin.name":"","skin.path":""}')
  for (const file of ['vela_data.bin', 'vela_system.bin', 'coredump.core']) {
    await writeFile(path.join(root, file), 'original')
  }
  const runtime = { kind: 'emulator', directory: root, id: host().id, version: '0.1.0', missing: [] }
  const image = { kind: 'system-images', directory: root, id: 'vela-watch-5.0', version: '20250716', missing: [] }
  return { kit, store, root, settings: { runtime, image, screen: band } }
}

test('a VVD requests the topology of the selected SDK runtime', async t => {
  const { kit, store, settings } = await sandbox(t)
  for (const [version, expected] of [['0.1.0', undefined], ['0.2.0', 2]]) {
    const runtime = { ...settings.runtime, version }
    const device = await store.create('lab', { ...settings, runtime })
    const [listed] = await listIdeVvds(kit, path.join(device.home, '.vela', 'vvd'))
    const ini = JSON.parse(await readFile(path.join(listed.directory, 'config.ini'), 'utf8'))
    assert.equal(ini['hw.cpu.ncore'], expected)
    await store.remove(device)
  }
})

test('selection survives enumeration, but not recreation or another owner', async t => {
  const { kit, store, root, settings } = await sandbox(t)
  assert.deepEqual(await store.list(), [])
  for (const name of ['..', '', 'cOn', 'foo/bar', 'a\\..\\..', 'LPT9', 'name.ini']) {
    await assert.rejects(store.create(name, settings), /设备名/)
  }
  const device = await store.create('lab', settings)
  assert.deepEqual(await store.list(), [device])
  await assert.rejects(store.create('lab', settings), /已存在/)
  const [listed] = await listIdeVvds(kit, path.join(device.home, '.vela', 'vvd'))
  assert.equal(listed.image, settings.image.id)
  assert.deepEqual(listed.screen, band)
  const config = JSON.parse(await readFile(path.join(listed.directory, 'config.ini'), 'utf8'))
  assert.equal('skin.name' in config || 'skin.path' in config, false)
  await writeFile(path.join(listed.directory, 'vela_data.bin'), 'private')
  assert.equal(await readFile(path.join(root, 'vela_data.bin'), 'utf8'), 'original')
  const first = await store.acquire(device)
  await assert.rejects(store.remove(device), { code: 'EEXIST' })
  await first.unlock()
  const second = await store.acquire(device)
  await first.unlock()
  await assert.rejects(store.acquire(device), { code: 'EEXIST' })
  await second.unlock()
  await store.remove(device)
  const replacement = await store.create(device.name, settings)
  await assert.rejects(store.remove(device), /替换/)
  assert.deepEqual(await store.get(device.name), replacement)
  await store.remove(replacement)
  assert.deepEqual(await readdir(store.directory), [])
})

test('an incomplete copy is never published or confused with a user directory', async t => {
  const { store, settings, root } = await sandbox(t)
  await rm(path.join(root, 'vela_data.bin'))
  await assert.rejects(store.create('lab', settings), { code: 'ENOENT' })
  assert.deepEqual(await readdir(store.directory), [])
  const unknown = path.join(store.directory, 'other')
  await mkdir(unknown)
  const [entry] = await store.list()
  assert.ok(entry.error)
  await assert.rejects(store.remove(entry))
  assert.deepEqual(await readdir(store.directory), ['other'])
})

test('IDE import is read-only, including a broken neighbor and external custom image', async t => {
  const { root, kit } = await sandbox(t)
  const ide = path.join(root, 'IDE')
  await mkdir(ide)
  await writeFile(path.join(ide, 'bad.ini'), '{}')
  await writeFile(path.join(ide, 'lab.ini'), '\uFEFF' + JSON.stringify({ path: root }))
  const config = JSON.stringify({ 'image.sysdir.1': 'custom', 'image.sysdir.2': 'default' })
  await writeFile(path.join(root, 'config.ini'), config)
  const [bad, lab] = await listIdeVvds(kit, ide)
  assert.match(bad.error, /path/)
  assert.equal(lab.directory, root)
  assert.equal(lab.imageDirectory, 'custom')
  assert.equal(await readFile(path.join(root, 'config.ini'), 'utf8'), config)
})

test('an IDE skin can supply a radius serialized as undefined by Toolkit 2.0.5', async t => {
  const { root, kit } = await sandbox(t)
  await mkdir(path.join(root, 'skin'))
  await writeFile(path.join(root, 'a.ini'), JSON.stringify({ path: '.' }))
  const config = { 'skin.path': 'skin', 'ide.lcd.radius': 'undefined', 'hw.lcd.width': '' }
  await writeFile(path.join(root, 'config.ini'), JSON.stringify(config))
  const layout = { parts: { device: { display: { width: 336, corner_radius: 40 } } } }
  await writeFile(path.join(root, 'skin', 'layout'), JSON.stringify(layout))
  class ConfigParser {
    parse(text) { return JSON.parse(text) }
    toObject(value) { return value }
  }
  kit.fromController = name => name === 'ini' ? JSON : { ConfigParser }
  const [device] = await listIdeVvds(kit, root)
  assert.equal(device.screen.width, 336)
  assert.equal(device.screen.radius, 40)
})
