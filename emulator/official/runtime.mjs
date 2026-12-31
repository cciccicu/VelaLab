// The CPU topology in a VVD and the QEMU launch options must agree.
// Runtime builds are independent of system image release dates.
import { constants } from 'node:fs'
import { copyFile, mkdir, readFile, unlink } from 'node:fs/promises'
import { homedir } from 'node:os'
import { unusedLoopbackPort } from './adb.mjs'
import path from 'node:path'
import { host } from './host.mjs'

const settings = new Map([
  ['0.1.0', Object.freeze({})],
  ['0.2.0', Object.freeze({ cores: 2 })]
])

export function runtimeSettings({ id, version }) {
  const selected = settings.get(version)
  if (id !== host().id || !selected) throw new Error(`此宿主未适配官方运行程序 ${id}@${version}`)
  return selected
}

function forwarding(port) {
  return `hostfwd=tcp:127.0.0.1:${port}-10.0.2.15:101`
}

export function launchOptions(name, { cores }, legacyPort, window = false) {
  const args = ['-vela', '-avd', name, '-show-kernel', ...(window ? [] : ['-no-window']), '-no-audio',
    '-grpc-use-token']
  if (legacyPort) args.push('-network-user-mode-options', forwarding(legacyPort))
  args.push('-qemu', '-device', 'virtio-snd,bus=virtio-mmio-bus.2', '-semihosting')
  if (cores) args.push('-smp', String(cores))
  return args
}

export async function environment({ home, runtime }) {
  const sdk = path.resolve(runtime.directory, '../..')
  const run = path.join(home, 'run')
  await mkdir(run, { recursive: true, mode: 0o700 })
  // The Windows runtime creates its file locks inside the emulator home.
  const user = path.join(home, '.android')
  await mkdir(user, { recursive: true, mode: 0o700 })
  return {
    ...process.env, HOME: home, USERPROFILE: home, LOCALAPPDATA: home, APPDATA: home,
    ANDROID_HOME: sdk, ANDROID_SDK_ROOT: sdk, ANDROID_USER_HOME: user,
    ANDROID_SDK_HOME: home, ANDROID_EMULATOR_HOME: user,
    ANDROID_AVD_HOME: path.join(home, '.vela', 'vvd'), XDG_RUNTIME_DIR: run,
    TMPDIR: run, TMP: run, TEMP: run
  }
}

// The Windows -vela launcher resolves names in the actual user profile even
// with ANDROID_AVD_HOME set. Publish only the descriptor, never the disks.
export async function prepareLaunch(device, settings, legacyPort, window) {
  if (process.platform !== 'win32') {
    return { name: device.name, args: launchOptions(device.name, settings, legacyPort, window) }
  }
  const name = 'velalab-' + device.id
  const directory = path.join(homedir(), '.vela', 'vvd')
  const file = path.join(directory, name + '.ini')
  const source = path.join(device.home, '.vela', 'vvd', device.name + '.ini')
  // Hyper-V can reserve the entire default emulator port range on Windows.
  const ports = [await unusedLoopbackPort(), await unusedLoopbackPort()]
  // With explicit serial ports the SDK only publishes a control endpoint
  // when its gRPC port is also specified.
  const args = ['-ports', ports.join(','), '-grpc', await unusedLoopbackPort(),
    ...launchOptions(name, settings, legacyPort, window)]
  await mkdir(directory, { recursive: true })
  await copyFile(source, file, constants.COPYFILE_EXCL)
  return { name, args, release: () => unlink(file) }
}

export async function registration(kit, device, pid, file, legacyPort, launchName = device.name) {
  const expected = path.join(device.home, '.vela', 'vvd', `${device.name}.vvd`)
  if (!host().registration(device.home, pid, file)) {
    throw new Error('官方模拟器注册文件与进程不匹配')
  }
  const info = kit.fromController('ini').parse(await readFile(file, 'utf8'))
  if (info['avd.name'] !== launchName || !info['avd.dir'] || path.relative(info['avd.dir'], expected) !== '') {
    throw new Error('官方模拟器注册文件与设备不匹配')
  }
  if (!/^\d+$/.test(info['port.serial'])) throw new Error('模拟器没有有效的 ADB 序列号')
  if (legacyPort && !info.cmdline?.split(/["\s]+/).includes(forwarding(legacyPort))) {
    throw new Error('SDK 注册信息未确认此次 4.0 调试端口转发')
  }
  return info
}
