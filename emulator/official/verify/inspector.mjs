import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'
import { prepareInspector } from '../inspector/broker.mjs'
import { components } from '../inspector/components.mjs'
import { observeConsole } from '../inspector/console.mjs'
import { observeDebugger } from '../inspector/debugger.mjs'
import { compareHeaps } from '../inspector/heap.mjs'
import { startPreInspector, startReleaseInspector } from '../inspector/legacy.mjs'
import { observeNetwork } from '../inspector/network.mjs'
import { readPageSource } from '../inspector/sources.mjs'
import { profile } from '../profile.mjs'
import { waitForGuest } from '../session.mjs'
import { heapMeasurements, heapWorkload } from './heap.mjs'
import { pulseLayout, withPulseInput } from './input.mjs'
import { withDebugInstall, withInstalledApp, withProbeCheck } from './install.mjs'
import { target, withInspectorProject } from './inspector-project.mjs'

// Resolve the line and column against the actual code being executed.
async function checkedPress(inspector, touch, bundle, prefix) {
  const debug = await observeDebugger(inspector)
  const file = 'pages/index/index.js'
  const page = await readPageSource(debug.sources, prefix + file, bundle.files.get(file).getData())
  const { scriptId } = page.script
  const lines = page.scriptSource.split('\n')
  const marker = "console.log('Pressed"
  const lineNumber = lines.findIndex(line => line.includes(marker))
  const columnNumber = lines[lineNumber].indexOf(marker)
  const { breakpointId } = await debug.breakpoint({ scriptId, lineNumber, columnNumber })
  try {
    const after = inspector.events.cursor
    await touch.one(260)
    let active = await debug.paused({ after, timeout: 30000 })
    try {
      const functions = active.frames.map(frame => frame.functionName)
      const generated = active.frames[0].location
      const original = page.original(generated)
      assert.match(original.url, /src\/pages\/index\/index\.ux$/)
      const key = (await active.variables()).find(item => item.name === 'key').value.value
      assert.equal(key, '1')
      const old = active
      active = await active.stepOver({ timeout: 30000 })
      await assert.rejects(old.variables(), /失效/)
      return { functions, key, generated, original, step: active.frames[0].location }
    } finally {
      await active.resume()
    }
  } finally {
    await debug.remove(breakpointId)
  }
}

async function inspect(session, inspector, bundle, touch, workload, thread) {
  const image = profile(session.device.image.id)
  const tree = await components(inspector)
  const counter = tree.elements.find(e => e.attributes.some(([k, v]) =>
    thread ? k === 'value' && v === 'PulsePad / 0' : k === 'class' && v === 'counter'))
  assert(counter, '没有找到 PulsePad 首页计数器')
  const style = (await tree.style(counter.id)).filter(e => ['color', 'fontSize', 'height'].includes(e.name))
  const js = await observeConsole(inspector)
  const network = await observeNetwork(inspector)
  const prefix = thread ? 'file://' + image.appDir + '/' + target + '/' : 'file://'
  const breakpoint = await checkedPress(inspector, touch, bundle, prefix)
  const { value } = await js.wait(e => e.params?.args?.[0]?.value === 'Pressed')
  const { transfer } = await network.finished({ timeout: 30000 })
  assert.equal(transfer.response.status, 200)
  assert.equal(transfer.received, 16)

  const measure = await heapMeasurements(inspector, workload)
  const first = await measure()
  const after = session.log.cursor
  await touch.stats()
  await pageShown(session, after, 'stats', thread)
  const stats = await components(inspector)
  if (image.manager === 'vapp') {
    assert(stats.elements.some(e => e.name === 'text' && e.value === 'Exit'),
      '未找到 PRE 退出按钮')
  }
  await assert.rejects(tree.style(counter.id), /更新/)
  const second = await measure()
  return {
    elements: [tree.elements.length, stats.elements.length], style, breakpoint,
    console: value.params.args.map(arg => [arg.type, arg.value]),
    network: { method: transfer.request.method, status: transfer.response.status, bytes: transfer.received },
    samples: [first.sample, second.sample],
    growth: workload.snapshots ? compareHeaps(first.snapshot, second.snapshot).slice(0, 3) : undefined
  }
}

async function pageShown(session, after, name, thread) {
  if (thread) {
    const { cursor } = await waitForGuest(session, ({ text }) =>
      text.includes(`[${thread}] [ap] [quickapp]`) && text.includes('new Page pages/' + name + ' '),
    { after, timeout: 60000 })
    return waitForGuest(session, ({ text }) => text.includes(`[${thread}] [ap] [AIOTJS]`) &&
      text.endsWith('wait show_event_sem_ OK'), { after: cursor, timeout: 60000 })
  }
  return waitForGuest(session, ({ text }) => text.includes('Page show page_info:name:pages/' + name),
    { after, timeout: 60000 })
}

function checkDevice(device, options, session) {
  const workload = heapWorkload(options)
  const image = profile(device.image.id)
  const pre = image.manager === 'vapp'
  const direct = image.inspector === 'direct'
  if (direct && session && !session.status().legacyPort) throw new Error('请先启用 4.0 调试端口')
  if (pre && !options.preFile) throw new Error('PRE 需要保留完整包供后续卸载，请指定 preFile')
  pulseLayout(device.screen)
  return { pre, direct, workload }
}

async function verify(apps, options, prepared) {
  const { scratch, preFile } = options
  const { session } = apps
  const { pre, direct, workload } = checkDevice(session.device, options, session)
  if (await apps.info(target)) throw new Error('测试包已安装，请使用空白测试设备')
  let inspector
  try {
    if (!direct) inspector = await prepareInspector(session, target)
    async function exercise(open) {
      const { file, bundle, requests } = await open()
      async function check(after, thread) {
        await pageShown(session, after, 'index', thread)
        const report = await withPulseInput(session, touch =>
          inspect(session, inspector, bundle, touch, workload, thread))
        assert.deepEqual(requests, ['/pulse?id=1'])
        return report
      }
      if (!direct) return await withDebugInstall(apps, inspector, file, check)
      if (!pre) {
        return await withInstalledApp(apps, target, file, async () => {
          const result = await startReleaseInspector(session, target)
          inspector = result.inspector
          return check(result.launch.debugger.after, result.launch.task.pid)
        })
      }
      // PRE can leave vapp alive after app.terminate(). Preserve the
      // original bundle outside the watcher, even on a failed launch.
      await writeFile(preFile, bundle.bytes, { flag: 'wx' })
      await apps.install(file)
      const result = await startPreInspector(session, target)
      inspector = result.inspector
      const report = await check(result.launch.debugger.after, result.launch.task.thread)
      const exit = await withPulseInput(session, touch => apps.requestExit(target, touch.exit))
      return { ...report, preFile, exit }
    }
    if (prepared) return await exercise(prepared)
    return await withInspectorProject(session.kit, pre, exercise, scratch)
  } finally {
    await inspector?.close()
  }
}

// On an already booted device, arm MQTT before starting the compiler.
export function verifyInspector(apps, options = {}) {
  return verify(apps, options)
}

// A slow build can outlive the startup window for Miwear's debug channel.
// This opt-in path starts neither the device nor an application by itself.
export function withInspectorProbe(kit, device, run, options = {}) {
  const settings = { ...options }
  const { pre } = checkDevice(device, settings)
  const { id } = device
  const image = device.image.id
  const toolkit = kit.toolkit
  if (!id) throw new Error('请选择已创建的测试设备')
  return withInspectorProject(kit, pre, open => withProbeCheck(run, apps => {
    const { session } = apps
    if (session.device.id !== id || session.device.image.id !== image || session.kit.toolkit !== toolkit) {
      throw new Error('调试设备或工具链与预编译选择不符')
    }
    return verify(apps, settings, open)
  }), settings.scratch)
}
