// Independent prototype. Local discovery is read-only and never downloads.
import { execFile } from 'node:child_process'
import { createHash } from 'node:crypto'
import { createReadStream, createWriteStream } from 'node:fs'
import { copyFile, lstat, mkdir, mkdtemp, readFile, readdir, rename, rm, stat, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { pipeline } from 'node:stream/promises'
import path from 'node:path'
import { promisify } from 'node:util'
import { catalog, release } from './catalog.mjs'
import { host, runtimeBinary } from './host.mjs'

const run = promisify(execFile)
const marker = '.velalab-official.json'
const imageFiles = ['nuttx', 'vela_data.bin', 'vela_system.bin', 'coredump.core']

export async function optional(promise) {
  try {
    return await promise
  } catch (error) {
    if (error.code !== 'ENOENT') throw error
  }
}

async function folders(directory) {
  const entries = await optional(readdir(directory, { withFileTypes: true }))
  return (entries ?? []).filter(e => e.isDirectory()).map(e => e.name).sort()
}

function requiredFiles(kind, id) {
  switch (kind) {
    case 'emulator':
      return [runtimeBinary(id), 'source.properties']
    case 'system-images':
      return imageFiles
    case 'modem_simulator':
      return ['modem_nvram.json']
    default:
      throw new Error(`无法识别官方组件 ${kind}`)
  }
}

async function describe(directory, kind, id, version) {
  const missing = []
  for (const name of requiredFiles(kind, id)) {
    const info = await optional(stat(path.join(directory, name)))
    if (!info?.isFile() || !info.size) missing.push(name)
  }
  const result = { kind, id, version, directory, missing }
  if (kind === 'emulator') {
    const props = await optional(readFile(path.join(directory, 'source.properties'), 'utf8'))
    result.buildId = props?.match(/^Pkg\.BuildId=(\d+)/m)?.[1]
    result.executable = path.join(directory, requiredFiles(kind, id)[0])
  }
  return result
}

// In an IDE installation the global system-images field is shared. It cannot
// establish the build date of any individual image, even if nuttx has an mtime.
export async function discoverSdk(root = path.join(homedir(), '.vela', 'sdk')) {
  root = path.resolve(root)
  const metadata = await optional(readFile(path.join(root, 'versions.json'), 'utf8'))
  let declared = {}
  let metadataError
  if (metadata !== undefined) {
    try {
      const value = JSON.parse(metadata.replace(/^\uFEFF/, ''))
      if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('应为 JSON 对象')
      declared = value
    } catch (error) {
      metadataError = `versions.json 无效 ${error.message}`
    }
  }
  const parts = []
  for (const kind of ['emulator', 'system-images']) {
    for (const id of await folders(path.join(root, kind))) {
      const version = kind === 'emulator' ? declared.emulator : undefined
      parts.push(await describe(path.join(root, kind, id), kind, id, version))
    }
  }
  const modem = path.join(root, 'modem_simulator')
  if ((await optional(stat(modem)))?.isDirectory()) {
    parts.push(await describe(modem, 'modem_simulator', 'modem_simulator', declared.modem_simulator))
  }
  return { root, declared, metadataError, parts }
}

// A managed install publishes a whole version directory only after verification.
// Different versions may coexist. No shared "current" link or migration step.
function location(root, part) {
  return path.resolve(root, 'packages', part.id, part.version)
}

function contents(base, part) {
  return part.kind === 'emulator' ? path.join(base, 'emulator', part.id) : path.join(base, part.kind)
}

async function installed(base, part) {
  const info = await optional(lstat(base))
  if (!info) return
  if (!info.isDirectory()) throw new Error(`官方组件目录无效 ${base}`)
  const receipt = JSON.parse(await readFile(path.join(base, marker), 'utf8'))
  if (receipt.sha256 !== part.sha256) throw new Error(`官方组件来源与清单不符 ${base}`)
  return describe(contents(base, part), part.kind, part.id, part.version)
}

export async function installedParts(root) {
  const parts = await Promise.all(catalog.map(part => installed(location(root, part), part)))
  return parts.filter(Boolean)
}

async function verify(file, part, signal) {
  if ((await stat(file)).size !== part.bytes) throw new Error(`${part.id} 压缩包长度不符`)
  const hash = createHash('sha256')
  for await (const block of createReadStream(file, { signal })) hash.update(block)
  if (hash.digest('hex') !== part.sha256) throw new Error(`${part.id} 压缩包 SHA-256 不符`)
}

function complete(part) {
  if (part.missing.length) throw new Error(`${part.directory} 缺少 ${part.missing.join(', ')}`)
  return part
}

export async function installPart(root, id, version, { archive, signal, progress } = {}) {
  const part = release(id, version)
  const destination = location(root, part)
  const current = await installed(destination, part)
  if (current) return { part: complete(current), source: 'cache' }

  await mkdir(path.dirname(destination), { recursive: true })
  const stage = await mkdtemp(path.join(path.dirname(destination), '.install-'))
  try {
    const zip = path.join(stage, 'resource.zip')
    const options = { windowsHide: true, signal, timeout: 30 * 60_000 }
    if (archive !== undefined) {
      await copyFile(archive, zip)
    } else {
      const response = await fetch(part.url, { signal })
      if (!response.ok || !response.body) throw new Error(`${part.id} 下载失败 HTTP ${response.status}`)
      let received = 0
      await pipeline(response.body, async function* (source) {
        for await (const chunk of source) {
          received += chunk.length
          if (received > part.bytes) throw new Error(`${part.id} 压缩包长度超出清单`)
          progress?.({ received, total: part.bytes })
          yield chunk
        }
      }, createWriteStream(zip), { signal })
    }
    await verify(zip, part, signal)
    const extracted = path.join(stage, 'extracted')
    const folder = path.join(extracted, part.kind)
    await mkdir(folder, { recursive: true })
    // Use native extractors for Unix permissions, shared-library links and
    // Windows paths. Only unpack archives pinned by the catalog above.
    const [tool, args] = host().extract(zip, folder)
    await run(tool, args, options)
    complete(await describe(contents(extracted, part), part.kind, part.id, version))
    await writeFile(path.join(extracted, marker), JSON.stringify(part, null, 2))
    signal?.throwIfAborted()
    await rename(extracted, destination)
    return { part: await installed(destination, part), source: archive === undefined ? 'download' : 'archive' }
  } finally {
    await rm(stage, { recursive: true, force: true })
  }
}
