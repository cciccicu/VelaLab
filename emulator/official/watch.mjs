import { fork } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdtemp, realpath, rm, stat } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { createInterface } from 'node:readline'
import { Events } from './events.mjs'
import { readBuildRpk } from './rpk.mjs'

// The Toolkit uses process.cwd(), signal handlers and mutable global
// compiler state. Each watcher owns an isolated worker and output tree.
export async function watchProject(kit, project, { scratch = tmpdir() } = {}) {
  project = await realpath(project)
  scratch = await realpath(scratch)
  if (existsSync(path.join(project, 'quickapp.config.js'))) {
    throw new Error('增量编译仅支持默认工程配置')
  }
  for (const file of ['src/app.ux', 'src/manifest.json']) {
    if (!(await stat(path.join(project, file))).isFile()) throw new Error(`需要普通文件 ${file}`)
  }
  const relative = path.relative(project, scratch)
  if (relative !== '..' && !relative.startsWith('..' + path.sep) && !path.isAbsolute(relative)) {
    throw new Error('增量编译工作目录需要位于源工程之外')
  }
  const root = await mkdtemp(path.join(scratch, 'vela-watch-'))
  const builds = new Events(64)
  const log = new Events(1024)
  let worker
  try {
    worker = fork(new URL('./watch-worker.mjs', import.meta.url), [], {
      cwd: root, windowsHide: true, execArgv: [], silent: true
    })
  } catch (error) {
    await rm(root, { recursive: true, force: true })
    throw error
  }
  for (const source of ['stdout', 'stderr']) {
    const lines = createInterface({ input: worker[source], crlfDelay: Infinity })
    lines.on('line', text => log.append({ source, text }))
  }
  // Only the compiler's own successful receipt can select a full RPK.
  // A diff containing app.js can have a plausible manifest and package id.
  const successful = new WeakSet()
  worker.on('message', message => {
    const build = Object.freeze({ ...message, root })
    if (!build.error && build.file && build.fullSha256) successful.add(build)
    builds.append(build)
  })
  const completed = new Promise(resolve => {
    let failure
    async function finish(code, signal) {
      const reason = failure ?? new Error(`增量编译进程已退出 ${code ?? signal}`)
      builds.end(reason)
      log.end(reason)
      let cleanupError
      try {
        await rm(root, { recursive: true, force: true })
      } catch (error) {
        cleanupError = error
      }
      resolve({ code, signal, failure, cleanupError })
    }
    // A parent-initiated IPC disconnect can leave 'close' undelivered.
    // Failed spawns, on the other hand, never report 'exit'.
    worker.once('exit', finish)
    worker.on('error', error => {
      failure = error
      if (!worker.pid) finish(null, null)
    })
  })
  worker.send({ toolkit: kit.toolkit, project })
  return {
    root, builds, log, completed,
    async readFull(build) {
      if (!successful.has(build)) throw new Error('请选择本次监听的成功构建回执')
      return readBuildRpk(kit, build)
    },
    async discard(revision) {
      if (!Number.isSafeInteger(revision) || revision < 1 || revision > builds.cursor) {
        throw new RangeError('无效的构建序号')
      }
      await rm(path.join(root, String(revision)), { recursive: true, force: true })
    },
    close() {
      if (worker.connected) worker.disconnect()
      return completed
    },
    kill() {
      worker.kill('SIGKILL')
      return completed
    }
  }
}
