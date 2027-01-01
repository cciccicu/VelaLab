import { readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve, isAbsolute } from 'node:path'
import { catalog, release, host, installPart, loadToolkit, VvdStore } from './index.mjs'
import { profile, screenFor, dpi } from './profile.mjs'
import { validateName } from './vvd.mjs'

function configFile() {
  if (process.platform === 'win32') {
    const base = process.env.APPDATA || join(homedir(), 'AppData/Roaming')
    return join(base, 'velalab', 'config.json')
  }
  if (process.platform === 'darwin') return join(homedir(), 'Library/Preferences/velalab/config.json')
  const base = process.env.XDG_CONFIG_HOME && isAbsolute(process.env.XDG_CONFIG_HOME)
    ? process.env.XDG_CONFIG_HOME
    : join(homedir(), '.config')
  return join(base, 'velalab', 'config.json')
}

function configuredDataDir() {
  const file = configFile()
  let text
  try {
    text = readFileSync(file, 'utf8')
  } catch (err) {
    if (err && err.code === 'ENOENT') return null
    throw new Error(`读取全局配置失败：${file} (${err.message})`)
  }
  let parsed
  try {
    parsed = JSON.parse(text)
  } catch (err) {
    throw new Error(`解析全局配置失败：${file} (${err.message})`)
  }
  if (!parsed || parsed.data_dir == null) return null
  if (typeof parsed.data_dir !== 'string' || !isAbsolute(parsed.data_dir)) {
    throw new Error(`全局配置中的 data_dir 必须是绝对路径：${parsed.data_dir}`)
  }
  return parsed.data_dir
}

function dataDirectory() {
  if (process.platform === 'win32') return process.env.LOCALAPPDATA || join(homedir(), 'AppData/Local')
  if (process.platform === 'darwin') return join(homedir(), 'Library/Application Support')
  if (process.env.XDG_DATA_HOME && isAbsolute(process.env.XDG_DATA_HOME)) return process.env.XDG_DATA_HOME
  return join(homedir(), '.local/share')
}

export function environment(values = {}) {
  const home = process.env.VELALAB_HOME || configuredDataDir() || join(dataDirectory(), 'velalab')
  const root = resolve(values.root || join(home, 'official'))
  const toolkit = values.toolkit || join(home, 'toolchains/quickapp/2.0.5/node_modules/aiot-toolkit')
  const store = () => new VvdStore(loadToolkit(toolkit), root)

  if (!isAbsolute(home)) throw new Error('VELALAB_HOME 必须为绝对路径')
  return { root, store }
}

export function presets() {
  const runtimes = catalog.filter(p => p.id === host().id).map(p => p.version)
  const images = catalog.filter(p => p.kind === 'system-images').map(({ id, version }) => {
    const { manager, experimental, inspector } = profile(id)
    const recommended = version === '20250716' ? '0.1.0' : '0.2.0'
    return { id, version, recommended, fixed: manager === 'xms', experimental: !!experimental, inspector }
  })
  return { images, runtimes, dpi, canopus: { supported: false } }
}

async function prepare(root, part, report) {
  const label = part.id + '@' + part.version
  let last = 0
  report({ stage: 'preparing', label })
  const start = performance.now()
  const { source, part: installed } = await installPart(root, part.id, part.version, {
    progress({ received, total }) {
      const now = performance.now()
      if (received !== total && now - last < 300) return
      last = now
      const speed = received / 1048576 / ((now - start) / 1000)
      report({ stage: 'download', label, received, total, speed })
    },
  })
  report({ stage: source === 'download' ? 'installed' : source, label })
  return installed
}

export async function createDevice(env, options, report = () => {}) {
  const { name, displayName, image, runtime, screen } = options
  validateName(name)
  const chosen = presets().images.find(p => p.id + '@' + p.version === image)
  if (!chosen) throw new Error('请指定清单内的镜像和日期')
  const settings = screenFor(chosen.id, screen ?? undefined)
  const devices = env.store()
  const get = part => prepare(env.root, part, report)
  const parts = {
    runtime: await get(release(host().id, runtime ?? chosen.recommended)),
    image: await get(release(chosen.id, chosen.version)),
    modem: await get(release('modem_simulator', '0.0.3')),
  }
  report({ stage: 'creating', label: displayName || name })
  const device = await devices.create(name, { ...parts, screen: settings, displayName: displayName?.trim() })
  return { name, image, runtime: device.runtime.version, screen: device.screen }
}
