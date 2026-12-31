import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import { host } from './host.mjs'

// Resolve through the selected Toolkit, including the controller's own adb
// dependency. aiot-toolkit 2.0.5 itself also depends on a different adb.
export function loadToolkit(directory) {
  const toolkit = path.resolve(directory)
  const file = path.join(toolkit, 'package.json')
  const load = createRequire(file)
  const { name, version } = JSON.parse(readFileSync(file, 'utf8'))
  if (name !== 'aiot-toolkit' || version !== '2.0.5') {
    throw new Error('官方模拟器原型需要 aiot-toolkit 2.0.5 目录')
  }
  const controller = load.resolve('@aiot-toolkit/emulator/package.json')
  const controllerVersion = load(controller).version
  if (controllerVersion !== '2.0.5') {
    throw new Error(`请使用 @aiot-toolkit/emulator 2.0.5，实际为 ${controllerVersion}`)
  }
  const fromController = createRequire(controller)
  const adbBin = path.resolve(path.dirname(fromController.resolve('@miwt/adb')), '..', 'bin')
  const adb = path.join(adbBin, host().adb)
  const assets = path.join(path.dirname(controller), 'lib', 'static')
  return { toolkit, version, controllerVersion, assets, adb, fromController }
}
