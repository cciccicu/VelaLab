// The development image uses Vela's package and activity managers. Miwear
// has its own asynchronous installer and application state machine.
import { randomUUID } from 'node:crypto'
import { stripVTControlCharacters } from 'node:util'
import { profile } from './profile.mjs'
import { packageName, pushBytes, readRpk } from './rpk.mjs'
import { waitForGuest } from './session.mjs'

function parseActivity(text, target) {
  const [tasks, services] = text.split('Services Information:')
  if (!tasks.includes('foreground task:') || services === undefined) {
    throw new Error(`无法解析 am dump ${text.slice(0, 160)}`)
  }
  const rows = tasks.split('\n')
  let task = null
  let tag
  for (const [index, row] of rows.entries()) {
    const match = row.match(/^\s*([^/\s]+)\/(\S+)\s+\[(\w+)\]/)
    if (!match || match[1] !== target) continue
    if (task) throw new Error(`am dump 中有多个 ${target} 活动，无法确认目标`)
    task = { target, activity: match[2], state: match[3] }
    // For a return to the foreground require the task's own AMS tag.
    // A package name alone can survive destruction and a new launch.
    const header = rows[index - 1]?.trim().match(/^Tag \[(\d+)\] \{([^}]+)\}:$/)
    if (header?.[2] === target) tag = header[1]
  }
  return { task, tag }
}

function parseInfo(text, target) {
  if (text === `get ${target} failed`) return null
  const field = key => text.match(new RegExp(`^\\s*${key}:\\s*([^\\n]+)$`, 'm'))?.[1].trim()
  if (field('package') !== target || field('appType') !== 'QUICKAPP') {
    throw new Error(`pm get 未确认快应用 ${target} ${text.slice(0, 160)}`)
  }
  return { target, path: field('installPath'), version: field('versionName'), entry: field('entry') }
}

// The AIOTJS warning alone does not identify a package or prove failure.
// Only enrich a confirmed AMS timeout with the thread that launched this
// exact activity. An interleaved line with no thread id stays in the log.
function creationReport(target, activity, tag) {
  const scheduled = `[AMS] scheduleLaunchActivity package:${target} activity:${activity} `
  const created = `reportActivityStatus called by ${target}/${activity} [created]`
  const expired = `wait Activity ${target}/${activity}[creating] reporting timeout!`
  let thread, timeout, warning
  return {
    observe(text) {
      if (tag && (text.includes(scheduled) || text.includes(created))) {
        throw new Error(`AMS 已发起新建 ${target}/${activity}，未确认恢复原任务 ${tag}`)
      }
      if (text.includes(expired)) timeout ??= text
      if (text.includes(scheduled)) {
        thread = text.match(/\[(\d+)\] \[\s*INFO\] \[ap\] \[AMS\] scheduleLaunchActivity /)?.[1]
      }
      if (thread && text.endsWith('] inspector server is not work') &&
          text.match(/\[(\d+)\] \[\s*INFO\] \[ap\] \[AIOTJS\] \[addApp:\d+\]/)?.[1] === thread) {
        warning ??= text
      }
    },
    check(last, cause) {
      if (timeout) throw new Error([timeout, warning, last].filter(Boolean).join('\n'), { cause })
    }
  }
}

async function command(session, text) {
  const { stdout, stderr } = await session.shell(text, { timeout: 60000 })
  if (stderr.trim()) throw new Error(`${text} 没有正常返回 ${stderr.trim()}`)
  return stripVTControlCharacters(stdout).trim()
}

export async function watchApps(session, { timeout = 120000, signal } = {}) {
  const image = profile(session.device.image.id)
  if (image.manager !== 'ams') throw new Error('此应用管理器仅适合 vela-watch-5.0')
  // The SDK can report "Boot completed" while pm and am are still
  // unavailable. Look for AMS itself, then confirm the task service.
  const marker = ({ text }) => /\[AMS\] start activity, target: action:action.system\.(BOOT_GUIDE|HOME)\b/.test(text)
  const { missed } = session.log.read()
  if (!missed) await waitForGuest(session, marker, { after: 0, timeout, signal })
  parseActivity(await command(session, 'am dump'))
  return new WatchApps(session, image.appDir)
}

class WatchApps {
  constructor(session, directory) {
    this.session = session
    this.directory = directory
  }

  async info(target) {
    return parseInfo(await command(this.session, `pm get ${packageName(target)}`), target)
  }

  async #activity(target) {
    packageName(target)
    return parseActivity(await command(this.session, 'am dump'), target)
  }

  async task(target) {
    return (await this.#activity(target)).task
  }

  async #requireStopped(target) {
    if (await this.task(target)) throw new Error(`请先停止快应用 ${target}`)
  }

  async install(file) {
    const { target, manifest, bytes } = await readRpk(this.session.kit, file)
    await this.#requireStopped(target)
    const stage = `${this.directory}/velalab-${randomUUID()}.rpk`
    await pushBytes(this.session, bytes, stage)
    // pm keeps its input even after an uninstall. Only remove the package
    // staged here, and do not guess whether a timed-out install is finished.
    const result = await command(this.session, `pm install ${stage}`)
    const cleanup = await command(this.session, `rm ${stage}`)
    if (result !== `onInstallResult: ${target}(success 0)`) {
      throw new Error(`安装 ${target} 未成功 ${result} ${cleanup}`)
    }
    const info = await this.info(target)
    if (!info || info.version !== String(manifest.versionName)) throw new Error(`回读 ${target} 的版本不一致`)
    return { ...info, result, cleanup }
  }

  async uninstall(target) {
    await this.#requireStopped(target)
    if (!await this.info(target)) throw new Error(`没有找到快应用 ${target}`)
    const result = await command(this.session, `pm uninstall ${target}`)
    if (result !== `onUninstallResult: ${target}(success 0)` || await this.info(target)) {
      throw new Error(`未确认卸载 ${target} ${result}`)
    }
    return { target, result }
  }

  async #change({ target, activity, tag }, action, { timeout = 60000, signal } = {}) {
    const starting = action === 'start'
    const prefix = `reportActivityStatus called by ${target}/${activity} `
    const expected = starting ? 'resumed' : 'destroyed'
    signal?.throwIfAborted()
    const after = this.session.log.cursor
    const result = await command(this.session, `am ${action} ${target}`)
    if (result) throw new Error(`am ${action} ${target} 未正常返回 ${result}`)
    // AMS can time out creating the activity, yet JS logs and a late
    // start may still follow. Preserve the cause and the terminal event.
    const report = starting ? creationReport(target, activity, tag) : undefined
    const { value } = await waitForGuest(this.session, ({ text }) => {
      report?.observe(text)
      return text.includes(prefix + `[${expected}]`) || (starting && (
        text.includes(prefix + '[destroyed]') ||
        (text.includes('Failed to open:') && text.includes(`/${target}/manifest.json`))
      ))
    }, { after, timeout, signal }).catch(error => {
      report?.check(error.message, error)
      throw error
    })
    report?.check(value.text)
    if (!value.text.includes(prefix + `[${expected}]`)) throw new Error(value.text)
    const { task, tag: current } = await this.#activity(target)
    const confirmed = starting ? task?.state === expected && task.activity === activity : !task
    if (!confirmed) throw new Error(`am dump 未确认 ${target}/${activity} ${expected}`)
    if (tag && tag !== current) throw new Error(`am dump 未确认恢复原任务 ${target} ${tag}`)
    return { target, task, changed: true, evidence: value.text }
  }

  async start(target, options) {
    const task = await this.task(target)
    if (task) {
      if (task.state === 'resumed') return { target, task, changed: false }
      throw new Error(`${target} 当前为 ${task.state}，无法确认新启动`)
    }
    const activity = (await this.info(target))?.entry
    if (!activity) throw new Error(`找不到快应用入口 ${target}`)
    return this.#change({ target, activity }, 'start', options)
  }

  // On AMS a background activity remains in the task stack as "stoped".
  // Request a foreground transition only for an existing quick app.
  async resume(target, options) {
    const entry = (await this.info(target))?.entry
    const { task, tag } = await this.#activity(target)
    if (!entry || !tag || task?.activity !== entry) throw new Error(`未确认已有快应用任务 ${target}`)
    if (task.state === 'resumed') return { target, task, tag, changed: false }
    if (task.state !== 'stoped') throw new Error(`${target} 当前为 ${task.state}，未确认已退到后台`)
    const result = await this.#change({ ...task, tag }, 'start', options)
    return { ...result, tag }
  }

  async stop(target, options) {
    const task = await this.task(target)
    if (!task) return { target, task: null, changed: false }
    return this.#change(task, 'stop', options)
  }

  async reload(target, options) {
    const previous = await this.stop(target, options)
    return { previous, current: await this.start(target, options) }
  }
}
