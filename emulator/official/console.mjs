import { writeFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { openSession as open } from './operations.mjs'
import { publish } from './ipc.mjs'

const commands = [
  'status  查看状态    ready  等待启动    logs  最近日志    shell 命令  执行 NSH',
  'pause  暂停    resume  继续    screenshot 路径  保存截图',
  'install 路径  安装快应用    run 包名  启动    inspect 包名  调试启动',
  'tree  组件树    heap  堆用量    detach  断开调试',
  'stop  正常关机    kill  强制结束当前设备    exit  关机并退出',
].join('\n')

export async function openSession(store, name, flags) {
  const active = await open(store, name, flags)
  try { await publish(active) }
  catch (error) {
    await active.session.kill()
    throw error
  }
  console.log(commands)
  async function execute(command, arg) {
    switch (command) {
      case 'help': return commands
      case 'status': return { ...active.session.status(), ...active.state() }
      case 'logs': return (await active.execute('logs', { limit: 30 })).entries
      case 'screenshot': {
        const { png } = await active.execute('screenshot')
        await writeFile(arg, Buffer.from(png, 'base64'), { flag: 'wx' })
        return resolve(arg)
      }
      case 'install': return active.execute(command, resolve(arg))
      default: return active.execute(command, arg)
    }
  }
  return { session: active.session, ready: active.ready, execute }
}
