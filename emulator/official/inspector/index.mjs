// Optional Inspector dependencies are loaded only by the debugging entry.
import { profile } from '../profile.mjs'
import { applications } from '../index.mjs'
import { packageName } from '../rpk.mjs'
export { components } from './components.mjs'
export { observeConsole } from './console.mjs'
export { observeSources } from './sources.mjs'
export { observeDebugger } from './debugger.mjs'
export { observeNetwork } from './network.mjs'
export { observeHeap, compareHeaps } from './heap.mjs'
export { hotUpdate } from './hot.mjs'

// In 5.0 the guest owns a single MQTT connection for this boot. Closing
// it on UI detach can abort vappxms while the guest app is still running.
// The broker already releases its sockets when the guest exits.
export function inspectorLauncher(session) {
  const image = profile(session.device.image.id)
  let channel
  return async target => {
    packageName(target)
    if (image.inspector === 'direct') {
      const { startPreInspector, startReleaseInspector } = await import('./legacy.mjs')
      const start = image.manager === 'vapp' ? startPreInspector : startReleaseInspector
      return start(session, target)
    }
    const { prepareInspector } = await import('./broker.mjs')
    const apps = await applications(session)
    channel ??= await prepareInspector(session, target)
    channel.selectTarget(target)
    const launch = await apps.start(target)
    try {
      await channel.attached()
    } catch (cause) {
      throw new Error(`已启动 ${target}，但 Inspector 未连接。${cause.message}`, { cause })
    }
    return { inspector: channel, launch }
  }
}
