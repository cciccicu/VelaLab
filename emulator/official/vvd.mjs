import { randomUUID } from 'node:crypto'
import { copyFile, cp, lstat, mkdir, mkdtemp, open, readFile, readdir, rename, rm, unlink, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import path from 'node:path'
import { host } from './host.mjs'
import { screenFor } from './profile.mjs'
import { runtimeSettings } from './runtime.mjs'
import { optional } from './sdk.mjs'

const vvdRoot = home => path.join(home, '.vela', 'vvd')
const stamp = '.velalab-vvd.json'
const readJson = async file => JSON.parse(await readFile(file, 'utf8'))

export function validateName(name) {
  if (typeof name !== 'string' || !/^[a-z0-9][a-z0-9_-]{0,63}$/i.test(name) ||
      /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i.test(name)) {
    throw new Error(`无效的官方设备名 ${name}`)
  }
}

async function readIni(kit, file) {
  const config = kit.fromController('ini').parse((await readFile(file, 'utf8')).replace(/^\uFEFF/, ''))
  // Toolkit 2.0.5 serializes absent optional fields as the word "undefined".
  for (const [key, value] of Object.entries(config)) {
    if (value === 'undefined' || value === '') delete config[key]
  }
  return config
}

async function readScreen(kit, directory, config) {
  let skin
  if (config['skin.path']) {
    const { ConfigParser } = kit.fromController('./lib/emulatorutil/skinLayoutParser')
    const parser = new ConfigParser()
    const text = await readFile(path.resolve(directory, config['skin.path'], 'layout'), 'utf8')
    skin = parser.toObject(parser.parse(text.replaceAll('\r', '')))
  }
  const display = skin?.parts?.device?.display
  const number = value => value == null || value === '' || !Number.isFinite(+value) ? undefined : +value
  return {
    width: number(config['hw.lcd.width'] ?? display?.width),
    height: number(config['hw.lcd.height'] ?? display?.height),
    shape: config['hw.lcd.shape'] || skin?.props?.shape,
    density: number(config['hw.lcd.density'] ?? skin?.props?.density),
    flavor: config['hw.device.flavor'] || skin?.props?.flavor,
    radius: number(config['ide.lcd.radius'] ?? display?.corner_radius)
  }
}

// IDE descriptors can refer to a custom image outside the SDK, or obtain
// their dimensions from a skin. Never migrate or write to imported paths.
export async function listIdeVvds(kit, directory = vvdRoot(homedir())) {
  const files = await optional(readdir(directory))
  const result = []
  for (const file of (files ?? []).filter(f => f.endsWith('.ini')).sort()) {
    const item = { name: path.basename(file, '.ini') }
    result.push(item)
    try {
      const descriptor = await readIni(kit, path.join(directory, file))
      if (!descriptor.path) throw new Error('设备描述缺少 path')
      item.directory = path.resolve(directory, descriptor.path)
      const config = await readIni(kit, path.join(item.directory, 'config.ini'))
      item.image = config['ide.image.type']
      item.imageDirectory = config['image.sysdir.1'] || config['image.sysdir.2']
      item.arch = config['hw.cpu.arch']
      item.screen = await readScreen(kit, item.directory, config)
    } catch (error) {
      item.error = error.message
    }
  }
  return result
}

function checkPart(part, kind) {
  if (part?.kind !== kind || !path.isAbsolute(part.directory)) {
    throw new Error(`请明确选择已安装的官方组件 ${kind}`)
  }
  if (part.missing.length) throw new Error(`${part.id} 缺少 ${part.missing.join(', ')}`)
}

async function prepare(kit, stage, device, { cores }) {
  const { name, screen, image, modem, home } = device
  const directory = path.join(vvdRoot(stage), `${name}.vvd`)
  await mkdir(directory, { recursive: true })
  const ini = kit.fromController('ini')
  const config = await readJson(path.join(kit.assets, 'avdConfigIni.json'))
  // Empty placeholders in the template select a nonexistent named skin.
  delete config['skin.name']
  delete config['skin.path']
  Object.assign(config, {
    AvdId: name, 'avd.ini.displayname': name, 'hw.audioInput': 'no',
    'hw.lcd.width': screen.width, 'hw.lcd.height': screen.height,
    'hw.lcd.shape': screen.shape, 'hw.lcd.density': screen.density,
    'hw.device.flavor': screen.flavor, 'ide.lcd.radius': screen.radius,
    'ide.image.type': image.id, 'image.sysdir.2': image.directory
  })
  if (cores) config['hw.cpu.ncore'] = cores
  const descriptor = { path: path.join(vvdRoot(home), `${name}.vvd`), 'path.rel': path.join('avd', `${name}.vvd`) }
  await writeFile(path.join(vvdRoot(stage), `${name}.ini`), ini.stringify(descriptor))
  await writeFile(path.join(directory, 'config.ini'), ini.stringify(config))
  // Never refresh from SDK mtimes on a later boot. A newer archive must not
  // overwrite data in a device bound to a previous version.
  for (const file of ['coredump.core', 'vela_data.bin', 'vela_system.bin']) {
    const copy = file === 'vela_system.bin' ? copyFile : host().copyDisk
    await copy(path.join(image.directory, file), path.join(directory, file))
  }
  if (modem) await cp(modem.directory, path.join(directory, 'modem_simulator'), { recursive: true })
  await writeFile(path.join(stage, stamp), JSON.stringify(device, null, 2))
}

// Each owned VVD has a separate emulator home and discovery directory. No
// deletion or lock path is ever obtained from an IDE .ini file.
export class VvdStore {
  constructor(kit, root) {
    this.kit = kit
    this.directory = path.resolve(root, 'vvds')
  }

  async #lock(name) {
    validateName(name)
    const file = path.join(this.directory, `.${name}.lock`)
    const handle = await open(file, 'wx')
    await handle.close()
    let release
    return () => release ??= unlink(file)
  }

  async create(name, { runtime, image, modem, screen, displayName }) {
    validateName(name)
    checkPart(runtime, 'emulator')
    checkPart(image, 'system-images')
    if (modem) checkPart(modem, 'modem_simulator')
    const settings = runtimeSettings(runtime)
    const home = path.join(this.directory, name)
    const device = { name, home, id: randomUUID(), runtime, image, screen: screenFor(image.id, screen) }
    if (modem) device.modem = modem
    if (displayName) device.displayName = displayName
    await mkdir(this.directory, { recursive: true })
    const unlock = await this.#lock(name)
    let stage
    try {
      if (await optional(lstat(home))) throw new Error(`官方设备已存在 ${name}`)
      stage = await mkdtemp(path.join(this.directory, '.new-'))
      await prepare(this.kit, stage, device, settings)
      await rename(stage, home)
      stage = undefined
      return device
    } finally {
      await unlock()
      if (stage) await rm(stage, { recursive: true, force: true })
    }
  }

  async get(name) {
    validateName(name)
    const home = path.join(this.directory, name)
    if (!(await lstat(home)).isDirectory()) throw new Error('设备目录无效')
    const device = await readJson(path.join(home, stamp))
    // An explicit VELALAB_HOME can differ from the default only in case on Windows.
    if (!path.isAbsolute(device.home) || path.relative(home, device.home) || device.name !== name || !device.id) {
      throw new Error('设备身份与目录不一致')
    }
    return { ...device, home }
  }

  async list() {
    const entries = await optional(readdir(this.directory, { withFileTypes: true }))
    const result = []
    for (const entry of entries ?? []) {
      if (!entry.isDirectory() || entry.name.startsWith('.')) continue
      try {
        result.push(await this.get(entry.name))
      } catch (error) {
        result.push({ name: entry.name, error: error.message })
      }
    }
    return result
  }

  async acquire({ name, id }) {
    const unlock = await this.#lock(name)
    try {
      const device = await this.get(name)
      if (device.id !== id) throw new Error('设备已被替换，请重新选择')
      return { device, unlock }
    } catch (error) {
      await unlock()
      throw error
    }
  }

  async remove(selected) {
    const { device, unlock } = await this.acquire(selected)
    try {
      await rm(device.home, { recursive: true })
    } finally {
      await unlock()
    }
  }
}
