import { prepareDiff } from '../diff.mjs'
import { profile } from '../profile.mjs'
import { components } from './components.mjs'

// Both 5.0 runtimes report lifecycle and HMR on the application's JS
// thread. The session log also contains other apps and console output.
function runtime({ text }) {
  const match = /^\[[^\]]+\] \[(\d+)\] (?:\[\s*INFO\] )?\[ap\] \[AIOTJS\] \[(run|show|hide|destroy|execute):\d+\] (.+)$/.exec(text)
  if (!match) return
  const [, thread, action, message] = match
  if (action === 'run' && !message.startsWith('Launching App - hap://app/')) return
  if (action === 'destroy' && !message.startsWith('App Closed - ')) return
  if ((action === 'show' || action === 'hide') && !message.startsWith(`Page ${action} page_info:name:`)) return
  if (action === 'execute' && message !== 'HMR_setScriptSource') return
  return { thread, action, message }
}

function currentPage(log, target, route) {
  const { cursor, entries } = log.read()
  const launch = `Launching App - hap://app/${target} ...`
  const shown = `Page show page_info:name:${route},`
  let thread, visible = false
  for (const line of entries) {
    const event = runtime(line)
    if (!event) continue
    if (event.action === 'run' && event.message === launch) {
      thread = event.thread
      visible = false
    } else if (event.thread === thread) {
      if (event.action === 'destroy' || event.action === 'run') thread = undefined
      if (event.action !== 'execute') visible = event.action === 'show' && event.message.startsWith(shown)
    }
  }
  if (!visible) throw new Error('未确认目标应用的当前页面，请先打开需要更新的页面')
  function relevant(line) {
    const event = runtime(line)
    if (event && (event.thread === thread || event.message === launch)) return event
  }
  function unchanged(after, phase) {
    const batch = log.read(after)
    if (batch.missed || batch.entries.some(relevant)) throw new Error(`${phase}期间无法确认原页面仍在前台`)
    return batch.cursor
  }
  return { cursor, relevant, shown, unchanged }
}

// HMR replaces a page VM on the development runtime. It does not promise
// to preserve private page state. Watch script and page events in the
// same application. An actual state assertion belongs to the developer.
export async function hotUpdate(apps, inspector, base, next, { timeout = 30000, signal } = {}) {
  const { session } = apps
  const image = profile(session.device.image.id)
  if (image.inspector !== 'mqtt') throw new Error('热更新需要 5.0 镜像')
  const stop = signal ? AbortSignal.any([signal, inspector.lifetime]) : inspector.lifetime
  stop.throwIfAborted()
  const update = await prepareDiff(apps, base, next)
  const { target, changes, files } = update
  const active = image.manager === 'xms' ? 'foreground' : 'resumed'
  if (!inspector.attachedTo(session, target) || (await apps.task(target))?.state !== active) {
    throw new Error('需要连接同一设备上正在运行的目标快应用')
  }
  const [file] = changes
  if (changes.length !== 1 || !file.startsWith('pages/') || !file.endsWith('.js')) {
    throw new Error('热更新仅支持单一页面脚本的变更')
  }
  const route = file.slice(0, file.lastIndexOf('/'))
  const page = currentPage(session.log, target, route)
  const options = { timeout, signal: stop }
  const content = files.get(file).getData().toString('utf8')
  stop.throwIfAborted()
  const diff = await update.apply()
  try {
    stop.throwIfAborted()
    const after = inspector.events.cursor
    const cursor = page.unchanged(page.cursor, '部署')
    await inspector.notify('HMR.setScriptSource', { packagename: target, file, content })
    const marker = await session.log.wait(page.relevant, { after: cursor, ...options })
    if (runtime(marker.value).action !== 'execute') throw new Error('执行热更新前应用或页面已改变')
    // A successful reload may hide the old page before showing its replacement.
    const refreshed = await session.log.wait(line => {
      const event = page.relevant(line)
      return event && event.action !== 'hide'
    }, { after: marker.cursor, ...options })
    if (!runtime(refreshed.value).message.startsWith(page.shown)) throw new Error('热更新后显示的页面与目标不符')
    // Reading the refreshed DOM also triggers CDP navigation events on
    // some Vela builds. Waiting for those first would stall the operation.
    const tree = await components(inspector, options)
    page.unchanged(refreshed.cursor, '读取组件树')
    const parsed = inspector.events.read(after).entries.find(e => e.method === 'Debugger.scriptParsed')
    stop.throwIfAborted()
    return { diff, file, route, scriptId: parsed?.params?.scriptId, elements: tree.elements.length }
  } catch (cause) {
    const error = new Error('设备文件已更新，未确认运行时热更新', { cause })
    error.diff = diff
    throw error
  }
}
