import { hash } from 'node:crypto'
import { cp, lstat, mkdir, readFile, rm, symlink, writeFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'
import adapter from '../../compilers/quickapp/src/adapter.cjs'

const root = process.cwd()
const work = path.join(root, 'project')
const src = path.join(work, 'src')

async function copySource(from, to) {
  await cp(from, to, {
    recursive: true,
    async filter(file) {
      const type = await lstat(file)
      if (!type.isDirectory() && !type.isFile()) throw new Error(`不支持的源文件类型 ${file}`)
      return true
    }
  })
}

async function run({ toolkit, project }) {
  const load = createRequire(path.join(toolkit, 'package.json'))
  const { VelaUxBuilder } = load(toolkit)
  const { default: Trigger } = load('file-lane/lib/enum/FileLaneTriggerType')
  const { HandlerType } = load('file-lane/lib/interface/IChangedFile')
  const chokidar = createRequire(load.resolve('file-lane/package.json'))('chokidar')
  const source = path.join(project, 'src')
  await mkdir(work)
  // The VelaLab quickapp template intentionally needs no npm project.
  const metadata = path.join(project, 'package.json')
  if (existsSync(metadata)) await copySource(metadata, path.join(work, 'package.json'))
  const modules = path.join(project, 'node_modules')
  if (existsSync(modules)) await symlink(modules, path.join(work, 'node_modules'), 'junction')
  process.chdir(work)
  adapter.configure(load, work, src, { projectPath: work, sourceRoot: 'src' })

  let success, failure
  const builder = new VelaUxBuilder({
    onBuildSuccess({ info }) { success = info },
    onBuildError(error) { failure = error }
  })
  async function compile(batch, job) {
    const lane = builder.fileLane
    const changed = []
    const refresh = !lane || failure || [...batch].some(([file, type]) =>
      type !== 'change' || !/\.(ux|js|json)$/.test(file))
    if (refresh) {
      await rm(src, { recursive: true, force: true })
      await copySource(source, src)
      if (lane) await lane.cleanOutput()
    } else {
      for (const file of batch.keys()) {
        const staged = path.join(src, file)
        await copySource(path.join(source, file), staged)
        changed.push({ path: staged, type: HandlerType.CHANGE })
      }
    }
    success = failure = undefined
    if (!lane) {
      job.mode = 'initial'
      await builder.build(work, { mode: 'development', watch: false, devtool: 'inline-source-map' })
    } else {
      job.mode = refresh ? 'refresh' : 'incremental'
      const fileList = lane.config.collectFile(refresh ? undefined : changed)
      job.selected = fileList.map(file => path.relative(work, file))
      await lane.build({ fileList, trigger: Trigger.UPDATE })
    }
    if (failure || !success?.rpk) throw failure ?? new Error('编译没有返回 RPK')
    // Subsequent Toolkit builds replace build/ and dist/. Snapshot both
    // RPKs before processing the next batch of edits.
    const folder = path.join(root, String(job.revision))
    await mkdir(folder)
    const file = path.join(folder, 'full.rpk')
    if (success.diffFile && path.resolve(success.diffFile) === path.resolve(success.rpk)) {
      throw new Error('编译器为完整包和差异包返回了同一路径')
    }
    async function snapshot(source, destination) {
      const bytes = await readFile(source)
      await writeFile(destination, bytes, { flag: 'wx' })
      return hash('sha256', bytes)
    }
    const fullSha256 = await snapshot(success.rpk, file)
    let diff, diffSha256
    if (success.diffFile) {
      diff = path.join(folder, 'diff.rpk')
      diffSha256 = await snapshot(success.diffFile, diff)
    }
    return { file, fullSha256, diff, diffSha256, diffList: success.diffList }
  }

  let revision = 0, base = null, active, timer
  const pending = new Map()
  async function emit() {
    const batch = new Map(pending)
    pending.clear()
    const job = { revision: ++revision, base, changed: [...batch.keys()] }
    const started = Date.now()
    try {
      Object.assign(job, await compile(batch, job))
      base = revision
    } catch (error) {
      failure = error
      job.error = String(error?.message ?? error)
    }
    if (process.connected) process.send({ ...job, elapsed: Date.now() - started })
  }
  function start() {
    if (active || !process.connected) return
    active = emit().finally(() => {
      active = undefined
      if (pending.size) schedule()
    })
  }
  function schedule() {
    clearTimeout(timer)
    timer = setTimeout(start, 75)
  }
  // FileLane 2.0.5 ignores hidden ancestor directories and only remembers
  // one queued build. Keep every dirty path while compilation is in flight.
  const watcher = chokidar.watch(source, { ignoreInitial: true, followSymlinks: false })
  let ready = false
  watcher.once('ready', () => { ready = true; start() })
  watcher.on('all', (type, absolute) => {
    const file = path.relative(source, absolute)
    if (path.isAbsolute(file) || file.split(path.sep).includes('..')) throw new Error('源文件路径无效')
    pending.set(file, type)
    if (ready) schedule()
  })
  const close = async () => {
    clearTimeout(timer)
    await watcher.close()
    await active
    await builder.dispose()
  }
  if (!process.connected) await close()
  else process.once('disconnect', close)
}

process.once('message', run)
