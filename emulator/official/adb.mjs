import { execFile, spawn } from 'node:child_process'
import { once } from 'node:events'
import { createServer } from 'node:net'
import { createInterface } from 'node:readline'
import { promisify } from 'node:util'

const run = promisify(execFile)

export async function unusedLoopbackPort() {
  const socket = createServer().listen(0, '127.0.0.1')
  await once(socket, 'listening')
  const { port } = socket.address()
  await new Promise(resolve => socket.close(resolve))
  return String(port)
}

// The adb distributed with controller 2.0.5 (platform tools 36.0.0)
// announces entry into its foreground server loop on stderr. Own that
// child, never send "kill-server" to a port or use the user's default adb.
export async function startAdb(kit, device, environment) {
  const port = await unusedLoopbackPort()
  const env = {
    ...environment,
    ANDROID_ADB_SERVER_PORT: port,
    ADB_LOCAL_TRANSPORT_MAX_PORT: '1', ADB_MDNS: '0', ADB_MDNS_AUTO_CONNECT: '0'
  }
  for (const key of ['ANDROID_SERIAL', 'ADB_VENDOR_KEYS', 'ADB_SERVER_SOCKET', 'ANDROID_ADB_SERVER_ADDRESS', 'ADB_TRACE']) {
    delete env[key]
  }
  const args = ['-P', port, '--one-device', device.id, 'server', 'nodaemon']
  const child = spawn(kit.adb, args, {
    windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'], env: { ...env, ADB_TRACE: 'adb' }
  })
  let problem
  child.on('error', error => { problem = error })
  const closed = new Promise(resolve => child.once('close', (code, signal) => resolve({ code, signal, problem })))
  const running = () => !!child.pid && child.exitCode === null && child.signalCode === null
  const stop = async () => {
    if (running()) child.kill('SIGKILL')
    await closed
  }
  try {
    await new Promise((resolve, reject) => {
      const lines = createInterface({ input: child.stderr })
      const timeout = setTimeout(() => finish(new Error('独立 ADB 服务启动超时')), 15000)
      let settled = false
      const finish = error => {
        if (settled) return
        settled = true
        clearTimeout(timeout)
        lines.close()
        child.stderr.resume()
        if (error) reject(error)
        else resolve()
      }
      let last
      lines.on('line', line => {
        last = line
        if (line.includes('Event loop starting')) finish()
      })
      closed.then(({ problem, code }) => finish(problem ?? new Error(`ADB 服务已退出 (${code}) ${last ?? ''}`)))
    })
  } catch (error) {
    await stop()
    throw error
  }
  function target(serial) {
    if (!running()) throw new Error('此实例的 ADB 服务已停止')
    if (!/^emulator-\d+$/.test(serial)) throw new Error('模拟器尚未完成 ADB 注册')
    return ['-P', port, '-s', serial]
  }
  return {
    env, running, closed, stop,
    async command(serial, args, { timeout = 30000, signal } = {}) {
      const { stdout, stderr } = await run(kit.adb, [...target(serial), ...args], {
        env, timeout, signal, windowsHide: true, maxBuffer: 8 * 1024 * 1024
      })
      return { stdout, stderr }
    },
    terminal(serial) {
      return spawn(kit.adb, [...target(serial), 'shell'], { env, windowsHide: true })
    }
  }
}
