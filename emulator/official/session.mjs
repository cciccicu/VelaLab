import { spawn } from 'node:child_process'
import path from 'node:path'
import { createInterface } from 'node:readline'
import { host } from './host.mjs'
import { startAdb, unusedLoopbackPort } from './adb.mjs'
import { Events } from './events.mjs'
import { profile } from './profile.mjs'
import { environment, prepareLaunch, registration, runtimeSettings } from './runtime.mjs'

// A function name can appear in a diagnostic before the service is ready.
const installer = /(?:^|\s)quickapp_rpk_installer_init:\s+rpk installer init done\s*$/
const assertion = /^(?:\[[^\]]+\] )+\[ap\] dump_assert_info: Assertion failed(?: panic)?\s*:\s*at file:/
const guestReset = /^(?:(?:\[[^\]]+\] )+\[ap\] )?no formatting: cpu_soft_reset\((?:assert|reboot)\)$/

function deadline(timeout, signal) {
  const clock = AbortSignal.timeout(timeout)
  return signal ? AbortSignal.any([signal, clock]) : clock
}

function guestSignal(session, signal) {
  const guest = session.guestLifetime
  if (!guest) return signal
  return signal ? AbortSignal.any([signal, guest]) : guest
}

// Keep raw host logs readable across guest resets. An app operation,
// however, must never consume evidence from a subsequent guest boot.
export function waitForGuest(session, test, options = {}) {
  return session.log.wait(test, { ...options, signal: guestSignal(session, options.signal) })
}

// Spawning and observing readiness are separate operations. A boot timeout
// leaves a live handle, diagnostics and the caller's explicit stop options.
export async function launch(store, selected, { legacyInspector = false, window = false } = {}) {
  const { device, unlock: unlockStore } = await store.acquire(selected)
  let adb, launch
  const unlock = async () => {
    try { await launch?.release?.() } finally { await unlockStore() }
  }
  try {
    const image = profile(device.image.id)
    if (legacyInspector && image.inspector !== 'direct') {
      throw new Error('仅 4.0 镜像使用直接调试端口')
    }
    const settings = runtimeSettings(device.runtime)
    adb = await startAdb(store.kit, device, await environment(device))
    const legacyPort = legacyInspector ? await unusedLoopbackPort() : undefined
    launch = await prepareLaunch(device, settings, legacyPort, window)
    const child = spawn(device.runtime.executable, launch.args, {
      cwd: adb.env.ANDROID_HOME, env: adb.env, windowsHide: !window, stdio: ['ignore', 'pipe', 'pipe']
    })
    return new Session(store.kit, device, adb, child, unlock, image, legacyPort, launch.name)
  } catch (error) {
    await adb?.stop()
    await unlock()
    throw error
  }
}

class Session {
  log = new Events(16384)
  #child
  #adb
  #serial
  #registration
  #legacyPort
  #launchName
  #advertised
  #marker
  #installer
  #end
  #guest = new AbortController()

  get guestLifetime() { return this.#guest.signal }

  constructor(kit, device, adb, child, unlock, image, legacyPort, launchName) {
    this.kit = kit
    this.device = device
    this.#adb = adb
    this.#child = child
    this.#legacyPort = legacyPort
    this.#launchName = launchName
    let startupError
    const miwear = image.manager === 'xms'
    for (const [source, input] of [['stdout', child.stdout], ['stderr', child.stderr]]) {
      const lines = createInterface({ input, crlfDelay: Infinity })
      lines.on('line', text => {
        if (!this.#serial && /^(ERROR|PANIC|FATAL)\s*\|/.test(text)) {
          startupError ??= text.replace(/^[A-Z]+\s*\|\s*/, '')
        }
        this.#advertised ??= text.match(/^INFO\s+\| Advertising in:\s+(.+)$/)?.[1].trim()
        if (!this.guestLifetime.aborted) {
          if (assertion.test(text) || (this.#serial && guestReset.test(text))) {
            this.#guest.abort(new Error('官方模拟器来宾系统中断 ' + text))
          } else {
            if (miwear && !this.#installer && installer.test(text)) this.#installer = text
            if (!this.#marker && (image.boot.test(text) || this.#installer)) this.#marker = text
          }
        }
        this.log.append({ source, text })
      })
    }
    let problem
    child.on('error', error => {
      problem = error.message
      this.log.append({ source: 'host', text: problem })
    })
    adb.closed.then(({ code, signal }) => {
      this.log.append({ source: 'host', text: `ADB 服务已退出 ${signal ?? code}` })
    })
    this.completed = new Promise(resolve => {
      child.once('close', (code, signal) => {
        if (!this.#serial) problem ??= startupError
        this.#end = { code, signal, problem }
        this.log.end(new Error(`官方模拟器已退出 ${problem ?? signal ?? code}`))
        Promise.all([adb.stop(), unlock()]).catch(error => {
          this.#end.cleanupError = error.message
        }).finally(() => resolve(this.#end))
      })
    })
  }

  status() {
    return {
      pid: this.#child.pid, name: this.device.name, id: this.device.id,
      serial: this.#serial, adbServer: this.#adb.running(), bootMarker: this.#marker,
      legacyPort: this.#registration ? this.#legacyPort : undefined,
      installerMarker: this.#installer, guestFailure: this.guestLifetime.reason?.message,
      logCursor: this.log.cursor, exit: this.#end
    }
  }

  async ready({ timeout = 120000, signal } = {}) {
    signal = guestSignal(this, deadline(timeout, signal))
    signal.throwIfAborted()
    // SDK 0.1.0 logs "Advertising in" before creating the file. Wait for
    // the independent boot event before opening the completed descriptor.
    if (!this.#marker || !this.#advertised) {
      await this.log.wait(() => this.#marker && this.#advertised, { signal, timeout })
    }
    if (!this.#registration) {
      this.#registration = await registration(this.kit, this.device, this.#child.pid, this.#advertised,
        this.#legacyPort, this.#launchName)
      this.#serial = `emulator-${this.#registration['port.serial']}`
    }
    await this.#command(['wait-for-device'], { signal, timeout })
    const { stdout } = await this.shell('uname -a', { signal, timeout })
    if (!/NuttX/.test(stdout)) throw new Error(`官方 NSH 未确认系统版本 ${stdout.trim()}`)
    return { ...this.status(), version: stdout.trim() }
  }

  #active() {
    if (this.#end || this.#child.exitCode !== null || this.#child.signalCode !== null) {
      throw new Error('官方模拟器已退出')
    }
    if (!this.#serial) throw new Error('请先等待官方模拟器完成注册')
  }

  #command(args, options = {}) {
    this.#active()
    const signal = guestSignal(this, options.signal)
    signal.throwIfAborted()
    return this.#adb.command(this.#serial, args, { ...options, signal })
  }

  shell(command, options) {
    return this.#command(['shell', command], options)
  }

  push(file, target, options) {
    return this.#command(['push', path.resolve(file), target], options)
  }

  pull(file, target, options) {
    return this.#command(['pull', file, path.resolve(target)], options)
  }

  terminal() {
    this.#active()
    this.guestLifetime.throwIfAborted()
    const terminal = this.#adb.terminal(this.#serial)
    const stop = () => {
      if (terminal.exitCode === null && terminal.signalCode === null) terminal.kill()
    }
    this.guestLifetime.addEventListener('abort', stop, { once: true })
    terminal.once('close', () => this.guestLifetime.removeEventListener('abort', stop))
    return terminal
  }

  controller() {
    this.#active()
    const info = this.#registration
    if (!info['grpc.token'] || !/^\d+$/.test(info['grpc.port'])) throw new Error('未发现带认证的本机 gRPC 服务')
    return this.kit.fromController('./lib/vvd/grpc').createGrpcClient(info)
  }

  async #exit(timeout) {
    let timer
    try {
      return await Promise.race([this.completed, new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error('等待官方模拟器退出超时')), timeout)
      })])
    } finally {
      clearTimeout(timer)
    }
  }

  async poweroff({ timeout = 30000 } = {}) {
    const until = performance.now() + timeout
    let transportError
    this.#active()
    try {
      // A reset invalidates app operations. A user-directed shutdown
      // remains possible if the guest shell has become responsive again.
      await this.#adb.command(this.#serial, ['shell', 'poweroff'], { timeout })
    } catch (error) {
      // Poweroff can close adbd before the shell's reply is written. Never
      // infer success from this, and never issue a second shutdown command.
      if (error.stderr?.trim() !== 'error: closed') throw error
      transportError = error.stderr.trim()
    }
    const exit = await this.#exit(Math.max(0, until - performance.now()))
    return { ...exit, transportError }
  }

  async kill({ timeout = 15000 } = {}) {
    const child = this.#child
    if (child.pid && child.exitCode === null && child.signalCode === null) {
      await host().kill(child, timeout)
    }
    return this.#exit(timeout)
  }
}
