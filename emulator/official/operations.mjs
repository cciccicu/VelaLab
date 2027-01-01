import { applications, Controller, launch, screenshot, input } from './index.mjs'
import { profile } from './profile.mjs'

export async function openSession(store, name, flags) {
  const device = await store.get(name)
  const image = profile(device.image.id)
  const legacyInspector = flags.debug && image.inspector === 'direct'
  if (flags.identity && device.id !== flags.identity) throw new Error('官方设备已被替换')
  const session = await launch(store, device, { window: flags.window, legacyInspector })
  // SDK registration becomes available only after ready(). Keep status and kill
  // independent of it, including when boot failed before the first frame.
  let control
  const controller = () => control ??= new Controller(session)
  let inspector
  let launchInspector
  let controls
  let paused = false
  const pointer = async () => controls ??= await input(controller())
  const state = () => ({ paused, inspecting: !!inspector?.ready, canStopApp: image.manager !== 'vapp' })

  async function detach() {
    if (inspector?.transport === 'websocket') await inspector.close()
    inspector = undefined
  }
  async function execute(command, arg) {
    switch (command) {
      case 'ready': return session.ready()
      case 'logs': {
        const limit = arg?.limit ?? 100
        const after = arg?.cursor ?? Math.max(0, session.log.cursor - limit)
        return session.log.read(after, limit)
      }
      case 'shell': return session.shell(arg)
      case 'tap': return (await pointer()).tap(arg, arg)
      case 'swipe': return (await pointer()).swipe(arg.from, arg.to, arg)
      case 'press': return (await pointer()).press(arg.key, arg)
      case 'pause': case 'resume': {
        const requested = command === 'pause' ? 'PAUSED' : 'RUNNING'
        const previous = await controller().state()
        const result = previous === requested
          ? { requested, observed: previous }
          : await controller().setPaused(command === 'pause')
        paused = result.observed === 'PAUSED'
        if (result.requested !== result.observed) throw new Error('虚拟机实际状态为 ' + result.observed)
        return { ...result, changed: previous !== result.observed }
      }
      case 'screenshot': {
        const frame = await screenshot(controller())
        if (frame.empty) throw new Error('当前无画面')
        return { png: frame.image.toString('base64'), width: frame.width, height: frame.height }
      }
      case 'install': return (await applications(session)).install(arg)
      case 'run': return (await applications(session)).start(arg)
      case 'app_stop': {
        const apps = await applications(session)
        if (!apps.stop) throw new Error('当前镜像不支持停止快应用')
        return apps.stop(arg)
      }
      case 'inspect': {
        if (inspector?.ready) throw new Error('请先执行 detach')
        await detach()
        launchInspector ??= (await import('./inspector/index.mjs')).inspectorLauncher(session)
        const result = await launchInspector(arg)
        inspector = result.inspector
        return result.launch
      }
      case 'tree': case 'heap':
        if (!inspector?.ready) throw new Error('请先用 inspect 包名 启动调试')
        if (command === 'heap') return inspector.request('Runtime.getHeapUsage')
        return (await (await import('./inspector/index.mjs')).components(inspector)).elements
      case 'detach': return detach()
      case 'kill': return session.kill()
      case 'stop':
        await detach()
        return session.poweroff()
      default: throw new Error('请输入 help 查看会话命令')
    }
  }
  return { session, execute, state, controller, pointer }
}
