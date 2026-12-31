import { hash } from 'node:crypto'
import { mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises'
import path from 'node:path'

// Package names are also part of NSH commands and device paths.
export function packageName(value) {
  if (typeof value !== 'string' || !/^[A-Za-z][A-Za-z0-9_]*(?:\.[A-Za-z][A-Za-z0-9_]*)+$/.test(value)) {
    throw new Error('无效的快应用包名')
  }
  return value
}

function entries(zip) {
  const files = new Map()
  for (const item of zip.getEntries()) {
    const name = item.entryName
    const parts = name.split('/')
    if (item.isDirectory) parts.pop()
    const type = (item.header.attr >>> 16) & 0xf000
    if (/[\\:\x00-\x1f]/.test(name) || parts.some(p => !p || p === '.' || p === '..') ||
        type === 0xa000 || files.has(name)) {
      throw new Error(`不支持的 RPK 条目 ${JSON.stringify(name)}`)
    }
    if (!item.isDirectory) files.set(name, item)
  }
  if (!files.size) throw new Error('空 RPK')
  return files
}

// Read once. A concurrent watch build may replace the path between
// checking the manifest and pushing the exact package we inspected.
export async function readRpk(kit, file) {
  return parseRpk(kit, await readFile(file))
}

// A partial build may include a manifest and even app.js. Bind each role
// to the worker's original bytes before parsing or deploying either one.
export async function readBuildRpk(kit, build, { diffFor } = {}) {
  const partial = diffFor !== undefined
  const file = partial ? build.diff : build.file
  const expected = partial ? build.diffSha256 : build.fullSha256
  if (!file || !expected) throw new Error('构建回执缺少文件或摘要')
  const bytes = await readFile(file)
  if (hash('sha256', bytes) !== expected) {
    throw new Error(`文件与构建回执中的${partial ? '差异' : '完整'}包不符`)
  }
  return parseRpk(kit, bytes, diffFor)
}

function parseRpk(kit, bytes, diffFor) {
  const Zip = kit.fromController('adm-zip')
  const files = entries(new Zip(bytes))
  const manifestEntry = files.get('manifest.json')
  const manifest = manifestEntry && JSON.parse(manifestEntry.getData().toString('utf8'))
  const target = packageName(diffFor ?? manifest?.package)
  if (manifestEntry && manifest?.package !== target) throw new Error('差异包与快应用包名不一致')
  return { bytes, files, manifest, target }
}

export async function pushBytes(session, bytes, destination, options) {
  const stage = await mkdtemp(path.join(session.device.home, '.push-'))
  try {
    const local = path.join(stage, 'payload')
    await writeFile(local, bytes)
    return await session.push(local, destination, options)
  } finally {
    await rm(stage, { recursive: true, force: true })
  }
}

// Miwear's NSH "cat" can return just the first 512 bytes with no error.
// Use the ADB file channel for the complete, potentially multi-line JSON.
export async function installedManifest(session, directory, target) {
  const root = `${directory}/${packageName(target)}`
  const stage = await mkdtemp(path.join(session.device.home, '.manifest-'))
  try {
    const local = path.join(stage, 'manifest.json')
    await session.pull(root + '/manifest.json', local, { timeout: 60000 })
    const manifest = JSON.parse(await readFile(local, 'utf8'))
    if (manifest.package !== target) throw new Error(`快应用目录与清单包名不符 ${target}`)
    return { target, path: root, version: String(manifest.versionName), versionCode: manifest.versionCode }
  } finally {
    await rm(stage, { recursive: true, force: true })
  }
}

// Compare all files with the full RPK. A Toolkit diff may carry its own
// certificate, which must itself match the selected patch byte for byte.
export async function verifyInstalled(session, directory, full, alternateCertificate, preserve) {
  if (preserve && full.files.has(preserve)) throw new Error(`不能跳过 RPK 中的文件 ${preserve}`)
  const staging = await mkdtemp(path.join(session.device.home, '.verify-'))
  try {
    const local = path.join(staging, 'installed')
    await session.pull(directory, local, { timeout: 60000 })
    const names = await readdir(local, { recursive: true, withFileTypes: true })
    const expected = new Set(full.files.keys())
    let preserved
    for (const item of names) {
      if (item.isDirectory()) continue
      const file = path.join(item.parentPath, item.name)
      const name = path.relative(local, file).split(path.sep).join('/')
      if (item.isFile() && name === preserve) {
        preserved = await readFile(file)
        continue
      }
      if (!item.isFile() || !expected.delete(name)) throw new Error(`安装目录包含未知文件 ${name}`)
      const actual = await readFile(file)
      if (actual.equals(full.files.get(name).getData())) continue
      if (name === 'META-INF/CERT' && alternateCertificate && actual.equals(alternateCertificate.getData())) continue
      throw new Error(`设备文件与构建版本不一致 ${name}`)
    }
    if (expected.size) throw new Error(`设备缺失文件 ${[...expected].join(', ')}`)
    if (preserve && !preserved?.length) throw new Error(`设备缺少生成的文件 ${preserve}`)
    return preserved
  } finally {
    await rm(staging, { recursive: true, force: true })
  }
}
