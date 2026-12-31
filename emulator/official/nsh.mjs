import { randomUUID } from 'node:crypto'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import path from 'node:path'
import { stripVTControlCharacters } from 'node:util'

// Some adbd builds silently truncate even a 2.7 KiB "ps" response.
// Capture one observation through the file channel, without re-running
// the command or confusing a missing tail with an absent app.
export async function readListing(session, command, { timeout = 60000, signal } = {}) {
  if (!['help', 'ps', 'ls /tmp', 'ls /data', 'ls /data/app', 'ls /data/quickapp/app'].includes(command)) {
    throw new Error('不支持此 NSH 列表查询')
  }
  signal?.throwIfAborted()
  const home = await mkdtemp(path.join(session.device.home, '.listing-'))
  const remote = '/data/velalab-' + randomUUID() + '.txt'
  const local = path.join(home, 'result')
  try {
    const { stdout, stderr } = await session.shell(command + ' > ' + remote, { timeout, signal })
    if (stdout.trim() || stderr.trim()) throw new Error(`无法导出 ${command} ${stdout} ${stderr}`)
    let failure, text
    try {
      await session.pull(remote, local, { timeout, signal })
      text = stripVTControlCharacters(await readFile(local, 'utf8'))
      if (!text.endsWith('\n')) throw new Error(`NSH 列表缺少结尾 ${command}`)
    } catch (error) {
      failure = error
    }
    try {
      const result = await session.shell('rm ' + remote, { timeout })
      if (result.stdout.trim() || result.stderr.trim()) throw new Error('无法清理 ' + remote)
    } catch (error) {
      if (!failure) throw error
      throw new AggregateError([failure, error], `${failure.message}。设备临时文件清理失败 ${remote}`, { cause: failure })
    }
    if (failure) throw failure
    return text.trim()
  } finally {
    await rm(home, { recursive: true, force: true })
  }
}

// Plain "help" lists the shell's own commands and (when enabled) the
// image's built-in apps. The same name may appear in both groups.
export function parseHelp(text) {
  const lines = stripVTControlCharacters(text).replaceAll('\r', '').trim().split('\n')
  if (!/^help usage:\s+help\b/i.test(lines.shift())) throw new Error('没有识别到 NSH 帮助列表')
  const commands = new Set()
  const apps = new Set()
  let group = commands
  for (const line of lines) {
    const row = line.trim()
    if (!row) continue
    if (row === 'Builtin Apps:' && group === commands) {
      group = apps
      continue
    }
    if (!/^\s/.test(line) || /[>:]/.test(row)) throw new Error(`无法解析 NSH 帮助行 ${row}`)
    for (const name of row.split(/\s+/)) group.add(name)
  }
  if (!commands.has('help')) throw new Error('NSH 内置命令列表不完整')
  return { commands: [...commands], apps: [...apps] }
}

export async function enumerateCommands(session, options) {
  return parseHelp(await readListing(session, 'help', options))
}
