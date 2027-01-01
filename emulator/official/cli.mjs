import { createInterface } from 'node:readline'
import { environment, createDevice } from './management.mjs'
import { parseArgs } from 'node:util'
import { catalog, discoverSdk, host, installedParts } from './index.mjs'
import { openSession } from './console.mjs'

const help = [
  '官方模拟器（不建议使用）· 仅支持快应用，不支持 Canopus',
  '通用 SDK 镜像的系统接口和外设行为可能与目标机型不同。日常调试建议使用 velalab emulator。',
  '用法  velalab official <命令> [--root 数据目录] [--toolkit aiot-toolkit目录]',
  '  --json                          以 JSON 输出查询和创建结果',
  '  catalog                         列出当前平台可用的镜像和运行程序',
  '  discover                        只读查看 AIoT IDE 的 SDK',
  '  parts                           查看独立目录内已安装的组件',
  '  list                            列出独立的官方虚拟设备',
  '  create 名称 镜像@日期             自动选择运行版本，可指定 --runtime 版本',
  '    --shape circle|rect|pill-shaped --width 宽 --height 高 --density DPI --flavor watch|band --radius 圆角',
  '  start 名称 [--window] [--debug]  启动交互终端，可开启窗口及 4.0 调试端口',
  '  console                         打开交互终端',
  '示例  create lab50 vela-watch-5.0@20261106',
  '      start lab50 --window',
  '首次使用请先执行 velalab toolchain install quickapp',
].join('\n')

function parse(args) {
  return parseArgs({ args, allowPositionals: true, options: {
    help: { type: 'boolean', short: 'h' }, root: { type: 'string' }, toolkit: { type: 'string' },
    json: { type: 'boolean' }, window: { type: 'boolean' }, debug: { type: 'boolean' },
    runtime: { type: 'string' }, shape: { type: 'string' }, flavor: { type: 'string' },
    width: { type: 'string' }, height: { type: 'string' }, radius: { type: 'string' }, density: { type: 'string' },
  } })
}

const { values, positionals } = parse(process.argv.slice(2))
const env = environment(values)
const { root, store } = env

async function manage([command, ...args], flags) {
  switch (command) {
    case 'help': return help
    case 'catalog': return catalog.filter(p => p.kind !== 'emulator' || p.id === host().id)
      .map(({ id, version, bytes, kind }) => kind === 'system-images'
        ? { id, version, bytes, canopus: { supported: false } }
        : { id, version, bytes })
    case 'discover': return discoverSdk()
    case 'parts': return installedParts(root)
    case 'list': return (await store().list()).map(({ name, image, runtime, error }) =>
      error ? { name, error } : { name, image: image.id + '@' + image.version, runtime: runtime.version })
    case 'create': {
      if (args.length !== 2) throw new Error('用法  create 名称 镜像@日期 [--runtime 版本]')
      const screen = { shape: flags.shape, flavor: flags.flavor }
      for (const key of ['width', 'height', 'radius', 'density']) {
        if (flags[key] !== undefined) screen[key] = Number(flags[key])
      }
      return createDevice(env, { name: args[0], image: args[1], runtime: flags.runtime, screen }, event => {
        if (event.stage === 'download') {
          const percent = (event.received * 100 / event.total).toFixed(1)
          process.stderr.write('\r' + event.label + '  ' + percent + '%  ' + event.speed.toFixed(1) + ' MiB/s   ')
        } else {
          const text = { preparing: '准备组件', cache: '已缓存', installed: '已下载', creating: '创建设备' }
          console.error('\r' + event.label + ' · ' + text[event.stage])
        }
      })
    }
    default: throw new Error('未知命令，请输入 help')
  }
}

async function terminal(initial) {
  const input = createInterface({ input: process.stdin, output: process.stdout })
  let active
  async function start(name, flags) {
    if (!name) throw new Error('请指定官方设备名称')
    const current = await openSession(store(), name, flags)
    active = current
    current.session.completed.then(exit => {
      if (active === current) active = undefined
      console.log('官方设备已退出', exit)
    })
    // Keep the terminal usable while the guest is booting or unresponsive.
    current.ready.then(
      status => { if (active === current) console.log('设备就绪', status.version) },
      error => { if (active === current) console.error(error.message) },
    )
  }
  input.on('SIGINT', () => {
    if (!active) return input.close()
    console.log('设备仍在运行。输入 exit 正常关机并退出，或用 kill 强制结束当前设备。')
    prompt()
  })
  const prompt = () => {
    input.setPrompt(active ? active.session.device.name + '> ' : 'official> ')
    if (process.stdin.isTTY) input.prompt()
  }
  try {
    const lines = input[Symbol.asyncIterator]()
    if (initial) await start(initial, values)
    else console.log(help)
    prompt()
    for await (const line of lines) {
      const [command, ...args] = line.trim().split(/\s+/)
      try {
        if (!command) continue
        if (command === 'exit') {
          if (active) await active.execute('stop')
          break
        }
        if (!active && command === 'start') {
          const options = parse(args)
          await start(options.positionals[0], options.values)
          continue
        }
        const arg = line.trim().slice(command.length).trim().replace(/^"(.*)"$/, '$1')
        const options = active ? undefined : parse([command, ...args])
        const result = active ? await active.execute(command, arg) : await manage(options.positionals, options.values)
        if (result !== undefined) console.dir(result, { depth: 5 })
      } catch (error) { console.error(error.message) }
      finally { if (!input.closed) prompt() }
    }
  } finally {
    input.close()
    if (active && !active.session.status().exit) {
      const { pid } = active.session.status()
      try { await active.execute('stop') }
      catch (error) { throw new Error('终端已断开，请检查官方模拟器进程 ' + pid + ' · ' + error.message) }
    }
  }
}

function showParts(parts) {
  if (!parts.length) console.log('暂无组件')
  for (const part of parts) {
    console.log(part.kind, part.id, part.version ?? '版本未知', part.directory)
    if (part.buildId) console.log('  构建编号', part.buildId)
    if (part.executable) console.log('  运行程序', part.executable)
    if (part.missing.length) console.log('  缺少', part.missing.join('、'))
  }
}

function show(command, result) {
  switch (command) {
    case 'catalog':
      for (const p of result) console.log(p.id + '@' + p.version, p.bytes, p.canopus ? '字节 · 不支持 Canopus' : '字节')
      break
    case 'discover':
      console.log('SDK 目录', result.root)
      for (const [key, version] of Object.entries(result.declared)) console.log('  声明版本', key, version)
      if (result.metadataError) console.log(result.metadataError)
      showParts(result.parts)
      break
    case 'parts':
      showParts(result)
      break
    case 'list':
      if (!result.length) console.log('暂无官方模拟器实例')
      for (const device of result) {
        if (device.error) console.log(device.name, '读取失败', device.error)
        else console.log(device.name, device.image, '运行版本', device.runtime)
      }
      break
    case 'create': {
      const s = result.screen
      console.log('已创建', result.name, result.image, '运行版本', result.runtime)
      console.log(s.flavor, s.shape, s.width + '×' + s.height, s.density, 'DPI  圆角', s.radius)
      break
    }
  }
}

async function main() {
  const [command, name] = positionals
  if (!command || values.help || command === 'help') return console.log(help)
  if (values.json && (command === 'console' || command === 'start')) {
    throw new Error('交互终端不支持 --json')
  }
  if (command === 'console') return terminal()
  if (command === 'start') {
    if (!name) throw new Error('请指定官方设备名称')
    return terminal(name)
  }
  const result = await manage(positionals, values)
  if (values.json) console.log(JSON.stringify(result, null, 2))
  else show(command, result)
}

main().catch(error => {
  console.error(error.message)
  process.exitCode = 1
})
