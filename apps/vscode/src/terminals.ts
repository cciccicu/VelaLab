import * as vscode from 'vscode'
import { randomUUID } from 'node:crypto'
import { unlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { StringDecoder } from 'node:string_decoder'
import type { Device, Session } from './api'
import { Client, message } from './client'

type ConsoleTool = 'nsh' | 'uart'
export type TerminalMethods = {
  'terminal/open': [Session & { tool: ConsoleTool; token: string }, void]
  'terminal/input': [{ token: string; data: string }, void]
  'terminal/gdb': [Session, string]
}

export class Terminals implements vscode.Disposable {
  private readonly active = new Map<string, vscode.Terminal>()

  private readonly debuggers = new Set<vscode.Terminal>()
  private readonly status = vscode.window.createStatusBarItem(
    'velalab.debugger',
    vscode.StatusBarAlignment.Left,
    46,
  )

  constructor(private client: Client) {
    this.status.command = 'velalab.activeDebugger'
    this.status.tooltip = 'GDB 终端已打开，设备可能处于暂停状态。点击返回终端。'
  }
  async showDebugger() {
    const items = [...this.debuggers].map((terminal) => ({ label: terminal.name, terminal }))
    const item =
      items.length === 1 ? items[0] : await vscode.window.showQuickPick(items, { title: '选择 GDB 终端' })
    item?.terminal.show()
  }
  private update() {
    this.status.text =
      '$(debug-alt) ' +
      (this.debuggers.size === 1 ? [...this.debuggers][0].name : 'GDB × ' + this.debuggers.size)
    if (this.debuggers.size) this.status.show()
    else this.status.hide()
  }

  async open(tool: ConsoleTool | 'gdb', device: Device, ref: Session): Promise<void> {
    const key = `${ref.id}/${ref.session}/${tool}`
    const existing = this.active.get(key)
    if (existing) return existing.show()
    const options = {
      name: `${tool.toUpperCase()} · ${device.name}`,
      location: vscode.TerminalLocation.Panel,
      isTransient: true,
    }
    let terminal: vscode.Terminal
    let script: string | undefined
    if (tool === 'gdb') {
      // VS Code owns the local debugger's console, including interrupt and history.
      const commands = await this.client.call('terminal/gdb', ref)
      script = join(tmpdir(), `velalab-${randomUUID()}.gdb`)
      await writeFile(script, commands, { flag: 'wx' })
      try {
        terminal = vscode.window.createTerminal({
          ...options,
          shellPath: 'gdb-multiarch',
          shellArgs: ['-nx', '-q', '-x', script],
        })
      } catch (e) {
        await unlink(script)
        throw e
      }
    } else {
      const pty = new DeviceConsole(this.client, tool, ref)
      terminal = vscode.window.createTerminal({ ...options, pty })
    }
    this.active.set(key, terminal)
    if (tool === 'gdb') {
      this.debuggers.add(terminal)
      this.update()
    }
    const listener = vscode.window.onDidCloseTerminal((closed) => {
      if (closed !== terminal) return
      listener.dispose()
      this.active.delete(key)
      if (this.debuggers.delete(terminal)) this.update()
      if (script) void unlink(script).catch((e) => this.client.output.appendLine(message(e)))
    })
    terminal.show()
  }

  dispose() {
    for (const terminal of this.active.values()) terminal.dispose()
    this.active.clear()
    this.status.dispose()
  }
}

class DeviceConsole implements vscode.Pseudoterminal {
  private readonly write = new vscode.EventEmitter<string>()
  private readonly done = new vscode.EventEmitter<void>()
  readonly onDidWrite = this.write.event
  readonly onDidClose = this.done.event
  private readonly stop = new vscode.CancellationTokenSource()
  private readonly cancellation = this.stop.token
  private readonly token = randomUUID()
  private readonly decoder = new StringDecoder('utf8')
  private readonly edit = lineEditor(
    (s) => this.write.fire(s),
    (s) => this.send(s),
  )
  private ready = false
  private inputs = Promise.resolve()

  constructor(
    private client: Client,
    private tool: ConsoleTool,
    private ref: Session,
  ) {}

  open() {
    const params = { ...this.ref, token: this.token, tool: this.tool }
    this.write.fire(`正在连接 ${this.tool.toUpperCase()}…\r\n`)
    void this.client
      .stream(
        'terminal/open',
        params,
        (data) => {
          if (this.cancellation.isCancellationRequested) return
          if (data === null) {
            this.ready = true
          } else if (typeof data === 'string') {
            const text = this.decoder.write(Buffer.from(data, 'base64'))
            this.write.fire(text.replace(/(?<!\r)\n/g, '\r\n'))
          }
        },
        this.cancellation,
      )
      .then(() => {
        this.write.fire(this.decoder.end())
        this.finish()
      })
      .catch((e) => this.failed(e))
  }

  private failed(e: unknown) {
    if (this.cancellation.isCancellationRequested) return
    const detail = `${this.tool.toUpperCase()} · ${message(e)}`
    this.client.output.appendLine(detail)
    void vscode.window.showInformationMessage(detail)
    this.finish()
  }

  private send(data: string) {
    this.inputs = this.inputs
      .then(() => this.client.call('terminal/input', { token: this.token, data }, this.cancellation))
      .catch((e) => this.failed(e))
  }

  handleInput(data: string) {
    if (!this.ready) return
    if (this.tool === 'uart') this.send(data)
    else this.edit(data)
  }

  private finish() {
    if (!this.cancellation.isCancellationRequested) this.done.fire()
    this.close()
  }

  close() {
    if (this.cancellation.isCancellationRequested) return
    this.ready = false
    this.stop.cancel()
    this.stop.dispose()
    this.done.dispose()
    this.write.dispose()
  }
}

// The firmware's sh uses FIFOs, with neither echo nor a terminal line editor.
function lineEditor(write: (text: string) => void, send: (text: string) => void) {
  const history: string[] = []
  let line: string[] = []
  let pos = 0
  let index = 0
  let draft = ''
  function left(chars: string[]) {
    const n = chars.reduce((sum, c) => sum + (/[^\x00-\u2e7f]/u.test(c) ? 2 : 1), 0)
    return n ? `\x1b[${n}D` : ''
  }
  function replace(next: string[], cursor = next.length) {
    write(left(line.slice(0, pos)) + '\x1b[K' + next.join('') + left(next.slice(cursor)))
    line = next
    pos = cursor
  }
  function reset() {
    line = []
    pos = 0
    index = history.length
    draft = ''
  }
  function key(k: string) {
    switch (k) {
      case '\r':
      case '\n': {
        const text = line.join('')
        if (text && text !== history.at(-1)) history.push(text)
        write('\r\n')
        send(text + '\n')
        return reset()
      }
      case '\x1b[A':
      case '\x1b[B':
        if (index === history.length) draft = line.join('')
        index = Math.min(history.length, Math.max(0, index + (k.endsWith('A') ? -1 : 1)))
        return replace(Array.from(history[index] ?? draft))
      case '\x1b[D':
        return replace(line, Math.max(0, pos - 1))
      case '\x1b[C':
        return replace(line, Math.min(line.length, pos + 1))
      case '\x1b[H':
      case '\x01':
        return replace(line, 0)
      case '\x1b[F':
      case '\x05':
        return replace(line)
      case '\x7f':
      case '\b':
        if (pos) replace([...line.slice(0, pos - 1), ...line.slice(pos)], pos - 1)
        return
      case '\x1b[3~':
        return replace([...line.slice(0, pos), ...line.slice(pos + 1)], pos)
      case '\x15':
        return replace([])
      case '\x0c':
        return write('\x1b[2J\x1b[H' + line.join('') + left(line.slice(pos)))
      case '\x03':
        write('^C\r\n')
        send(line.length ? '\n' : k)
        return reset()
      case '\x04':
        if (!line.length) send('exit\n')
        return
      default:
        if (k < ' ') return
        if (pos === line.length) {
          line.push(k)
          pos++
          write(k)
        } else replace([...line.slice(0, pos), k, ...line.slice(pos)], pos + 1)
    }
  }
  return (data: string) => {
    if (data.startsWith('\x1b')) return key(data)
    for (const k of data.replace(/\r\n/g, '\r')) key(k)
  }
}
