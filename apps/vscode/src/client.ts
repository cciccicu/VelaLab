import * as vscode from 'vscode'
import * as path from 'node:path'
import { spawn } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { existsSync } from 'node:fs'
import { createMessageConnection, MessageConnection, ProgressType, ResponseError } from 'vscode-jsonrpc/node'
import type { CreateDevice, CreateProgress, Methods } from './api'
import { backend, locate } from './installation'

export function message(e: unknown) {
  return e instanceof Error ? e.message : String(e)
}

export class Client {
  private connection?: MessageConnection
  private close?: () => void
  readonly output = vscode.window.createOutputChannel('VelaLab')

  private installation?: string

  constructor(private developmentRoot?: string) {}

  async discover() {
    const root = await locate(
      this.developmentRoot ?? vscode.workspace.getConfiguration('velalab').get<string>('installRoot'),
    )
    if (root !== this.installation) {
      this.disconnect()
      this.installation = root
    }
    return root !== undefined
  }

  get available() {
    return this.installation !== undefined
  }

  async configure() {
    const [uri] =
      (await vscode.window.showOpenDialog({
        title: '选择 VelaLab 安装根目录（包含 bin 和 libexec）',
        canSelectFolders: true,
        canSelectFiles: false,
        openLabel: '使用此目录',
      })) ?? []
    if (!uri) return
    if (!existsSync(backend(uri.fsPath))) throw new Error('目录中没有 ' + backend(uri.fsPath))
    await vscode.workspace
      .getConfiguration('velalab')
      .update('installRoot', uri.fsPath, vscode.ConfigurationTarget.Global)
  }

  officialConsole() {
    const terminal = vscode.window.createTerminal({
      name: 'VelaLab · 官方模拟器',
      shellPath: path.join(this.root(), 'bin', process.platform === 'win32' ? 'velalab.exe' : 'velalab'),
      shellArgs: ['official', 'console'],
    })
    terminal.show()
  }

  private root() {
    if (!this.installation) throw new Error('尚未找到 VelaLab 核心组件。安装后请刷新工程和设备。')
    return this.installation
  }

  private connect(): MessageConnection {
    const root = this.root()
    const process = spawn(backend(root), [], { cwd: root, windowsHide: true })
    const conn = createMessageConnection(process.stdout, process.stdin)
    this.connection = conn
    process.stderr.setEncoding('utf8').on('data', (chunk) => this.output.append(chunk))
    process.on('error', (err) => this.output.appendLine(err.message))
    conn.onError(([err]) => this.output.appendLine(err.message))
    conn.onClose(() => {
      if (this.connection === conn) {
        this.output.appendLine('VelaLab 后端连接中断。')
        this.disconnect()
      }
    })
    conn.onNotification('project/output', ({ text }: { text: string }) => this.output.append(text))
    this.close = () => {
      conn.dispose()
      process.stdin.end()
    }
    conn.listen()
    return conn
  }

  createDevice(args: CreateDevice, report: (value: CreateProgress) => void) {
    return this.stream('device/create', { ...args, token: randomUUID() }, report)
  }

  async stream<M extends keyof Methods, T>(
    method: M,
    params: Methods[M][0] & { token: string },
    report: (value: T) => void,
    cancel?: vscode.CancellationToken,
  ): Promise<Methods[M][1]> {
    const conn = this.connection ?? this.connect()
    const subscription = conn.onProgress(new ProgressType<T>(), params.token, report)
    try {
      return await this.call(method, params, cancel)
    } finally {
      subscription.dispose()
    }
  }

  async previewEvent(token: string, event: object) {
    await this.connection?.sendNotification('preview/event', { ...event, token })
  }

  async call<M extends keyof Methods>(
    method: M,
    params: Methods[M][0],
    token?: vscode.CancellationToken,
  ): Promise<Methods[M][1]> {
    if (token?.isCancellationRequested) throw new vscode.CancellationError()
    const conn = this.connection ?? this.connect()
    try {
      return await conn.sendRequest<Methods[M][1]>(method, params, ...(token ? [token] : []))
    } catch (err) {
      if (err instanceof ResponseError) {
        if (err.code === -32800) throw new vscode.CancellationError()
        const details = err.data?.report ?? err.data?.receipt
        if (details) this.output.appendLine(JSON.stringify(details, null, 2))
      }
      throw err
    }
  }

  disconnect() {
    this.connection = undefined
    this.close?.()
    this.close = undefined
  }

  dispose() {
    this.disconnect()
    this.output.dispose()
  }
}
