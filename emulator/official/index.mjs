// Public surface for the SDK images. No dependency on a native firmware instance.
export { catalog, release } from './catalog.mjs'
export { host } from './host.mjs'
export { discoverSdk, installedParts, installPart } from './sdk.mjs'
export { loadToolkit } from './toolkit.mjs'
export { VvdStore, listIdeVvds } from './vvd.mjs'
export { launch } from './session.mjs'
export { Controller } from './controller.mjs'
export { screenshot, frames } from './display.mjs'
export { input, miwearPointer } from './input.mjs'
export { enumerateCommands } from './nsh.mjs'
export { watchProject } from './watch.mjs'
export { prepareDiff, applyStoppedDiff, diffAndReload } from './diff.mjs'

import { watchApps } from './apps.mjs'
import { miwearApps } from './miwear.mjs'
import { preApps } from './pre.mjs'
import { profile } from './profile.mjs'

export async function applications(session, options) {
  const { manager } = profile(session.device.image.id)
  return { ams: watchApps, xms: miwearApps, vapp: preApps }[manager](session, options)
}
