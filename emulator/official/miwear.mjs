// Miwear exposes pm and am but has no "pm get" or "am dump". Their
// return values precede XMS completion, sometimes by tens of seconds.
import { stripVTControlCharacters } from 'node:util'
import { startWithAddress } from './inspector/address.mjs'
import { readListing } from './nsh.mjs'
import { profile } from './profile.mjs'
import { installedManifest, packageName, pushBytes, readRpk } from './rpk.mjs'
import { waitForGuest } from './session.mjs'

const busy = new WeakSet()
const foreground = new Set(['foreground', 'forground'])

export function transition(text, target) {
  const tail = text.split('quickapp_state_trans: ' + target + ': ')[1]
  return tail?.match(/^\[\w+\]-->\[(\w+)\]/)?.[1]
}

// A debugger disconnect can end the app while the host is transferring
// the ps listing. Do not stop a replacement task, even if its PID matches.
function exitedDuringQuery(session, target, after, signal) {
  session.guestLifetime?.throwIfAborted()
  signal?.throwIfAborted()
  const { entries, missed } = session.log.read(after)
  if (missed) throw new Error('查询进程期间 Miwear 应用状态记录已被覆盖')
  let exited = false
  for (const { text } of entries) {
    const state = transition(text, target)
    if (!state) continue
    if (exited || state === 'launching') throw new Error(`查询进程期间 Miwear 应用已切换 ${target}`)
    exited = state === 'stopped'
  }
  return exited
}

export function installReceipt(text, stage, target) {
  if (text.includes(`executeInstall: rpk install: ${stage} ${target} success`) ||
      text.includes(`rpk_install_status: rpk file [${stage}] installed`)) return 'installed'
  if (text.includes('installRpk: installation is running, please wait')) return 'busy'
  if (/uv_mq_read_cb: install prepare failed|rpk_install_status: rpk install failed/.test(text)) return 'failed'
}

export function processFor(text, target) {
  const rows = text.split('\n')
  if (!/^\s*PID\s/.test(rows.shift())) throw new Error('无法识别 NSH 进程列表')
  const matches = rows.map(line => line.trim().split(/\s+/)).filter(parts => parts.includes(target))
  if (!matches.length) return null
  if (matches.length !== 1 || !/^\d+$/.test(matches[0][0])) throw new Error(`无法确定进程 ${target}`)
  return Number(matches[0][0])
}

// XMS may generate an icon beside the original PNG. It is not signed
// RPK content. Only recognize the exact output confirmed for this app.
export function generatedIcon(session, directory, previous, current, changes) {
  if (typeof previous.manifest.icon !== 'string') return
  const source = previous.manifest.icon.replace(/^\//, '')
  if (!source.endsWith('.png') || !previous.files.has(source)) return
  const file = source.slice(0, -4) + '.bin'
  if (changes.includes(source) || current.files.has(file)) {
    throw new Error('Miwear 图标或缓存路径变化，请全量安装')
  }
  const { entries } = session.log.read()
  const prefix = 'quickapp_make_icon_url: '
  const installed = entries.findLastIndex(({ text }) =>
    installReceipt(text, directory + '.rpk', previous.target) === 'installed')
  const wrote = entries.findLastIndex(({ text }) =>
    text.trimEnd().endsWith(prefix + 'write bin file: ' + directory + '/' + file))
  if (installed < 0 || wrote <= installed || !entries.slice(wrote + 1).some(({ text }) =>
    text.includes('quickapp_register_app: app[') && text.trimEnd().endsWith(' icon: [' + directory + '/' + file + ']'))) {
    throw new Error('缺少本次 Miwear 图标生成与注册记录，请全量安装')
  }
  return file
}

async function change(session, run) {
  if (busy.has(session)) throw new Error('此 Miwear 实例已有应用操作进行中')
  busy.add(session)
  try {
    return await run()
  } finally {
    busy.delete(session)
  }
}

async function command(session, text) {
  const { stdout, stderr } = await session.shell(text, { timeout: 90000 })
  if (stderr.trim()) throw new Error(`${text} 出错 ${stderr.trim()}`)
  return stripVTControlCharacters(stdout).trim()
}

async function confirm(session, cmd, test, { signal, timeout = 180000 } = {}) {
  signal?.throwIfAborted()
  const after = session.log.cursor
  const result = await command(session, cmd)
  if (result) throw new Error(`${cmd} 未正常返回 ${result}`)
  const { value } = await waitForGuest(session, ({ text }) => test(text), { after, timeout, signal })
  return value.text
}

export async function miwearApps(session, { timeout = 180000, signal } = {}) {
  const image = profile(session.device.image.id)
  if (image.manager !== 'xms') throw new Error('请选择官方 Miwear 镜像')
  if (!session.status().serial) throw new Error('请先连接官方模拟器')
  signal?.throwIfAborted()
  session.guestLifetime?.throwIfAborted()
  if (!session.status().installerMarker) {
    await waitForGuest(session, () => session.status().installerMarker, { timeout, signal })
  }
  return new MiwearApps(session, image.appDir)
}

class MiwearApps {
  constructor(session, directory) {
    this.session = session
    this.directory = directory
  }

  async #list() {
    const text = await readListing(this.session, 'ls ' + this.directory)
    if (!text.startsWith(this.directory + ':')) throw new Error(`无法枚举 Miwear 应用目录 ${text}`)
    return new Set(text.split(/\s+/).slice(1))
  }

  async info(target) {
    packageName(target)
    if (!(await this.#list()).has(target + '/')) return null
    return installedManifest(this.session, this.directory, target)
  }

  async task(target) {
    packageName(target)
    const pid = processFor(await readListing(this.session, 'ps'), target)
    const last = this.session.log.read().entries.findLast(({ text }) => transition(text, target))
    const state = last && transition(last.text, target)
    if (pid === null) {
      if (state && state !== 'stopped') throw new Error(`进程列表与 Miwear 应用状态不一致 ${target} ${state}`)
      return null
    }
    return { target, pid, state: foreground.has(state) ? 'foreground' : state }
  }

  async #requireStopped(target) {
    if (await this.task(target)) throw new Error(`请先停止 Miwear 快应用 ${target}`)
  }

  install(file, options) {
    return change(this.session, async () => {
      const { target, bytes, manifest } = await readRpk(this.session.kit, file)
      await this.#requireStopped(target)
      const stage = `${this.directory}/${target}.rpk`
      const files = await this.#list()
      if (files.has(target + '.rpk')) throw new Error(`设备已有待安装的文件 ${stage}`)
      if (files.has(target + '/')) await this.info(target)
      options?.signal?.throwIfAborted()
      await pushBytes(this.session, bytes, stage, { timeout: 90000 })
      // The installer consumes the staged file. Starting an app while the
      // worker is still active can put all subsequent commands in a queue.
      const classify = text => installReceipt(text, stage, target)
      const evidence = await confirm(this.session, 'pm install ' + stage, classify, options)
      if (classify(evidence) !== 'installed') throw new Error(`未确认 ${target} 安装，服务报告 ${evidence}`)
      const info = await this.info(target)
      if (!info || info.version !== String(manifest.versionName) || info.versionCode !== manifest.versionCode) {
        throw new Error(`未确认 Miwear 快应用安装版本 ${target}`)
      }
      return { ...info, evidence }
    })
  }

  uninstall(target, options) {
    return change(this.session, async () => {
      await this.#requireStopped(target)
      if (!await this.info(target)) throw new Error(`未安装 Miwear 快应用 ${target}`)
      const evidence = await confirm(this.session, 'pm uninstall ' + target,
        text => text.trimEnd().endsWith('uninstalled app: ' + target), options)
      if (await this.info(target)) throw new Error(`未确认 Miwear 快应用卸载 ${target}`)
      return { target, evidence }
    })
  }

  async #setRunning(target, start, options) {
    const after = this.session.log.cursor
    const before = await this.task(target)
    if (!start && exitedDuringQuery(this.session, target, after, options?.signal)) {
      const current = await this.task(target)
      if (!exitedDuringQuery(this.session, target, after, options?.signal) || current) {
        throw new Error(`Miwear 退出事件与当前进程列表不一致 ${target}`)
      }
      return { target, changed: false, task: null }
    }
    if (!start && !before) return { target, changed: false, task: null }
    if (start && before) {
      if (before.state === 'foreground' && !options?.debug) return { target, changed: false, task: before }
      throw new Error(`快应用 ${target} 已有运行进程 ${before.pid}`)
    }
    if (start && !await this.info(target)) throw new Error(`未安装 Miwear 快应用 ${target}`)
    const launch = () => this.#run(target, start, options)
    if (start && options?.debug) return startWithAddress(this.session, target, launch, options)
    return launch()
  }

  async #run(target, start, options) {
    const cmd = (start ? 'am start ' : 'am stop ') + target
    const evidence = await confirm(this.session, cmd, text => {
      const state = transition(text, target)
      return state === 'stopped' || (start && foreground.has(state))
    }, options)
    if (start && transition(evidence, target) === 'stopped') throw new Error(evidence)
    const task = await this.task(target)
    if (start ? task?.state !== 'foreground' : task) throw new Error(`进程列表未确认 ${cmd}`)
    return { target, task, changed: true, evidence }
  }

  start(target, options) {
    return change(this.session, () => this.#setRunning(target, true, options))
  }

  stop(target, options) {
    return change(this.session, () => this.#setRunning(target, false, options))
  }

  reload(target, options) {
    return change(this.session, async () => {
      const previous = await this.#setRunning(target, false, options)
      return { previous, current: await this.#setRunning(target, true, options) }
    })
  }
}
