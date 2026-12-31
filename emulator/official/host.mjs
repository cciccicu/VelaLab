// Resolve the host tools separately from the guest image and SDK version.
// Reading another platform's SDK inventory is allowed. Running it is not.
import { execFile } from 'node:child_process'
import { constants } from 'node:fs'
import { copyFile } from 'node:fs/promises'
import path from 'node:path'
import { promisify } from 'node:util'
import { copyDisk } from './disk.mjs'

const run = promisify(execFile)

export function runtimeBinary(id) {
  return id.startsWith('windows-') ? 'emulator.exe' : 'emulator'
}

const linux = Object.freeze({
  id: 'linux-x86_64',
  posix: true,
  adb: 'linux/adb',
  copyDisk,
  extract: (archive, folder) => ['unzip', ['-q', archive, '-d', folder]],
  registration(home, pid, file) {
    const expected = path.join(home, 'run', 'avd', 'running', `pid_${pid}.ini`)
    return path.relative(file, expected) === ''
  },
  kill(child) {
    child.kill('SIGKILL')
  }
})

const windows = Object.freeze({
  id: 'windows-x86_64',
  posix: false,
  adb: 'win/adb.exe',
  copyDisk: (source, destination) => copyFile(source, destination, constants.COPYFILE_EXCL),
  extract: (archive, folder) => ['tar.exe', ['-xf', archive, '-C', folder]],
  // The SDK launcher can start a separate process. The descriptor still
  // needs to identify our VVD by its name and exact data directory.
  registration(home, pid, file) {
    return path.win32.isAbsolute(file) && /[\\/]avd[\\/]running[\\/]pid_\d+\.ini$/.test(file)
  },
  kill(child, timeout) {
    return run('taskkill.exe', ['/T', '/F', '/PID', String(child.pid)], { windowsHide: true, timeout })
  }
})

export function host(platform = process.platform, arch = process.arch) {
  if (arch === 'x64' && platform === 'linux') return linux
  if (arch === 'x64' && platform === 'win32') return windows
  throw new Error(`官方 SDK 原型未适配 ${platform}-${arch}`)
}
