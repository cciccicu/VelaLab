// Optional Inspector dependencies are loaded only by the debugging entry.
import { profile } from '../profile.mjs'
import { applications } from '../index.mjs'
export { components } from './components.mjs'
export { observeConsole } from './console.mjs'
export { observeSources } from './sources.mjs'
export { observeDebugger } from './debugger.mjs'
export { observeNetwork } from './network.mjs'
export { observeHeap, compareHeaps } from './heap.mjs'
export { hotUpdate } from './hot.mjs'

export async function startInspector(session, target, options) {
  const image = profile(session.device.image.id)
  if (image.inspector === 'direct') {
    const { startPreInspector, startReleaseInspector } = await import('./legacy.mjs')
    const start = image.manager === 'vapp' ? startPreInspector : startReleaseInspector
    return start(session, target, options)
  }
  const { prepareInspector } = await import('./broker.mjs')
  const apps = await applications(session, options)
  const inspector = await prepareInspector(session, target, options)
  try {
    const launch = await apps.start(target, options)
    await inspector.attached(options)
    return { inspector, launch }
  } catch (error) {
    await inspector.close()
    throw error
  }
}
