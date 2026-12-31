// In the PRE image vapp owns the display and runs directly from an
// extracted package. The presence of "pm" and "am" in help is misleading.
import { randomUUID } from 'node:crypto'
import { setTimeout as delay } from 'node:timers/promises'
import { stripVTControlCharacters } from 'node:util'
import { applyStoppedDiff, readInstalledBuild } from './diff.mjs'
import { readListing } from './nsh.mjs'
import { profile } from './profile.mjs'
import { installedManifest, packageName, pushBytes, readRpk, verifyInstalled } from './rpk.mjs'
import { waitForGuest } from './session.mjs'

const busy = new WeakSet()

async function command(session, cmd, { timeout = 90000, signal } = {}) {
  const { stdout, stderr } = await session.shell(cmd, { timeout, signal })
  if (stderr.trim()) throw new Error(`${cmd} 出错 ${stderr.trim()}`)
  return stripVTControlCharacters(stdout).trim()
}

async function emptyReply(session, cmd) {
  const text = await command(session, cmd)
  if (text) throw new Error(`${cmd} 未正常返回 ${text}`)
}

async function list(session, directory) {
  const text = await readListing(session, 'ls ' + directory)
  if (!text.startsWith(directory + ':')) throw new Error(`无法枚举 PRE 快应用目录 ${text}`)
  return new Set(text.split(/\s+/).slice(1))
}

async function change(session, run) {
  if (busy.has(session)) throw new Error('此 PRE 实例已有应用操作进行中')
  busy.add(session)
  try {
    return await run()
  } finally {
    busy.delete(session)
  }
}

export function preProcess(text, target) {
  packageName(target)
  const lines = text.trim().split('\n')
  if (!/^PID\s+GROUP\s/.test(lines.shift()) || !lines.some(row => /\bsh -c ps$/.test(row))) {
    throw new Error('无法确认完整的 PRE 进程列表')
  }
  const rows = lines.map(line => line.trim().split(/\s+/))
  const wrappers = rows.filter(row => row.includes('vapp') || row.includes('vappcli'))
  const hosts = wrappers.filter(row => row.includes('app/' + target))
  const workers = rows.filter(row => row.includes(target))
  if (!hosts.length && !workers.length) return { task: null, occupied: wrappers.length > 0 }
  const [host] = hosts
  const [worker] = workers
  if (hosts.length !== 1 || !/^\d+$/.test(host[0]) || host[1] !== host[0] || workers.length > 1 ||
      (worker && (worker[1] !== host[0] || !/^\d+$/.test(worker[0])))) {
    throw new Error(`无法确认 PRE 快应用任务组 ${target}`)
  }
  return {
    task: { target, pid: Number(host[0]), thread: worker ? Number(worker[0]) : undefined },
    occupied: true
  }
}

export function preApps(session) {
  const image = profile(session.device.image.id)
  if (image.manager !== 'vapp') throw new Error('此应用管理器仅适合 vela-pre-4.0')
  if (!session.status().serial) throw new Error('请先连接官方模拟器')
  session.guestLifetime?.throwIfAborted()
  return new PreApps(session, image.appDir)
}

class PreApps {
  constructor(session, directory) {
    this.session = session
    this.directory = directory
  }

  async info(target) {
    packageName(target)
    if (!(await list(this.session, this.directory)).has(target + '/')) return null
    return installedManifest(this.session, this.directory, target)
  }

  async #process(target, options) {
    packageName(target)
    return preProcess(await readListing(this.session, 'ps', options), target)
  }

  async task(target, options) {
    return (await this.#process(target, options)).task
  }

  install(file) {
    const { session, directory } = this
    return change(session, async () => {
      const full = await readRpk(session.kit, file)
      const { target } = full
      const contents = await list(session, directory)
      if (contents.has(target + '/') || contents.has(target)) throw new Error(`PRE 安装目录已存在 ${target}`)
      if (await this.task(target)) throw new Error(`PRE 应用仍在运行 ${target}`)
      const root = `${directory}/${target}`
      const stage = `${directory}/velalab-${randomUUID()}.rpk`
      await pushBytes(session, full.bytes, stage, { timeout: 90000 })
      await emptyReply(session, 'mkdir ' + root)
      const output = await command(session, `unzip -o ${stage} -d ${root}`)
      await emptyReply(session, 'rm ' + stage)
      await verifyInstalled(session, root, full)
      const info = await installedManifest(session, directory, target)
      return { ...info, files: full.files.size, output }
    })
  }

  update(base, next) {
    return change(this.session, () => applyStoppedDiff(this, base, next))
  }

  uninstall(file) {
    return this.#remove(async () => ({ full: await readRpk(this.session.kit, file) }))
  }

  uninstallBuild(build) {
    return this.#remove(() => readInstalledBuild(this.session.kit, build))
  }

  // "rm -r" is the official PRE uninstall path. Require the original
  // complete package and an exact match before touching the directory.
  #remove(read) {
    const { session } = this
    return change(session, async () => {
      const { full, alternateCertificate } = await read()
      const { target } = full
      const installed = await this.info(target)
      if (!installed) throw new Error(`未安装 PRE 应用 ${target}`)
      if (await this.task(target)) throw new Error(`请先退出 PRE 应用 ${target}`)
      await verifyInstalled(session, installed.path, full, alternateCertificate)
      await emptyReply(session, 'rm -r ' + installed.path)
      if (await this.info(target)) throw new Error(`PRE 应用目录仍然存在 ${target}`)
      return { target, files: full.files.size }
    })
  }

  start(target, { timeout = 90000, signal, debug = false } = {}) {
    const { session } = this
    return change(session, async () => {
      if (debug && !session.status().legacyPort) throw new Error('请在启动时显式启用 4.0 调试端口')
      const before = await this.#process(target, { signal })
      if (before.task?.thread && !debug) return { target, task: before.task, changed: false }
      if (before.occupied) throw new Error('PRE 已有 vapp 任务，请先退出')
      if (!await this.info(target)) throw new Error(`未安装 PRE 应用 ${target}`)
      const after = session.log.cursor
      const commandLine = debug ? 'vapp --jsdebugger=10.0.2.15:101' : 'vapp'
      const reply = await command(session, commandLine + ' app/' + target + ' &', { timeout, signal })
      const pid = reply.match(/^vapp \[(\d+):\d+\]$/)?.[1]
      if (!pid) throw new Error(`无法确认 vapp 任务号 ${reply}`)
      const launch = await waitForGuest(session, ({ text }) =>
        text.includes('[AIOTJS]') && text.includes('Launching App - hap://app/' + target + ' ...'),
      { after, timeout, signal })
      const thread = launch.value.text.match(/\[(\d+)\] \[ap\] \[AIOTJS\]/)?.[1]
      if (!thread) throw new Error('无法确认 PRE 应用线程')
      const shown = await waitForGuest(session, ({ text }) =>
        text.includes(`[${thread}] [ap] [AIOTJS]`) &&
        (text.endsWith('wait show_event_sem_ OK') || text.endsWith('App Closed - ' + target)),
      { after: launch.cursor, timeout, signal })
      if (!shown.value.text.endsWith('wait show_event_sem_ OK')) throw new Error(shown.value.text)
      const task = await this.task(target, { signal })
      if (task?.pid !== Number(pid) || task.thread !== Number(thread)) {
        throw new Error(`进程列表未确认 PRE 启动 ${target}`)
      }
      const receipt = { target, task, changed: true, evidence: shown.value.text }
      if (debug) {
        const { missed, entries } = session.log.read(after)
        const message = entries.find(({ text }) => text.includes(`[${thread}] [ap] [AIOTJS]`) &&
          text.endsWith('start cdp server success.'))
        if (missed || !message) throw new Error('未确认本次 PRE 应用线程的调试服务')
        receipt.debugger = { after, evidence: message.text }
      }
      return receipt
    })
  }

  // There is no demonstrated general-purpose stop for vapp. The caller
  // explicitly invokes a known in-app exit action exactly once.
  requestExit(target, request, { timeout = 60000, signal } = {}) {
    const { session } = this
    return change(session, async () => {
      if (typeof request !== 'function') throw new Error('PRE 需要应用自己的退出操作')
      const previous = await this.task(target, { signal })
      if (!previous) return { target, task: null, changed: false, status: 'not-running' }
      if (!previous.thread) throw new Error('PRE 应用线程尚未就绪或已结束')
      const after = session.log.cursor
      const deadline = AbortSignal.timeout(timeout)
      signal = signal ? AbortSignal.any([deadline, signal]) : deadline
      signal.throwIfAborted()
      await request()
      const { value } = await waitForGuest(session, ({ text }) =>
        text.includes(`[${previous.thread}] [ap] [AIOTJS]`) && text.endsWith('App Closed - ' + target),
      { after, timeout, signal })
      // The UI task can outlive the JS thread indefinitely. Distinguish
      // these results so callers cannot mistake JS exit for a full stop.
      let observations = 0
      for (;;) {
        const task = await this.task(target, { signal })
        observations++
        if (task && (task.pid !== previous.pid || (task.thread && task.thread !== previous.thread))) {
          throw new Error('PRE 应用已被另一任务替换')
        }
        if (!task?.thread) {
          const status = task ? 'wrapper-remains' : 'exited'
          return { target, task, previous, changed: true, status, evidence: value.text, observations }
        }
        await delay(250, undefined, { signal })
      }
    })
  }
}
