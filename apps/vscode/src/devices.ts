import * as vscode from 'vscode'
import * as path from 'node:path'
import { Artifact, Device, Kind, Preset, Session, Source, State } from './api'
import { Client, message } from './client'
import { choose, progress } from './ui'

const sources = { quickapp: '快应用', navigation: '页面导航', system: '系统' }
const cleanName = (text: string, board: string) => text.replace(' (' + board.toUpperCase() + ')', '')
const label = (item: Preset) => cleanName(item.name, item.board)

export class Devices {
  items: Device[] = []
  private selected?: string
  private identifiers = new Set<string>()
  private readonly log = vscode.window.createOutputChannel('VelaLab · 设备日志')
  private stream?: vscode.CancellationTokenSource
  private generation = 0

  constructor(
    private client: Client,
    private state: vscode.Memento,
    private changed: () => void,
  ) {
    this.selected = state.get<string>('device')
  }

  get current() {
    return this.items.find((d) => d.id === this.selected)
  }

  async refresh() {
    const generation = ++this.generation
    const rows = await this.client.call('device/list', {})
    if (generation !== this.generation) return
    this.identifiers = new Set(rows.map((row) => row.id))
    this.items = []
    for (const row of rows) {
      if ('error' in row) this.client.output.appendLine('读取设备 ' + row.id + ' 失败 · ' + row.error)
      else
        this.items.push({
          ...row,
          model: cleanName(row.model, row.board),
          name: cleanName(row.name, row.board),
        })
    }
    if (!this.current) {
      this.stopLogs()
      if (!this.selected && this.items.length === 1) this.selected = this.items[0].id
    }
    this.changed()
  }

  select(device: Device) {
    if (this.selected !== device.id) this.stopLogs()
    this.selected = device.id
    void this.state.update('device', device.id)
    this.changed()
    return device
  }

  async pick(force = false): Promise<Device> {
    if (!force && this.current) return this.current
    await this.refresh()
    if (!force && this.current) return this.current
    const options = this.items.map((d) => ({
      label: d.name,
      description: (d.running ? '运行中' : '已关机') + ' · ' + d.version,
      detail: d.name !== d.model ? d.model : undefined,
      device: d as Device | undefined,
    }))
    const pick = await choose(
      vscode.window.showQuickPick([...options, { label: '$(add) 新建设备…', device: undefined }], {
        title: '选择模拟器',
      }),
    )
    return pick.device ? this.select(pick.device) : await this.create()
  }

  async create() {
    const models = await this.client.call('device/presets', {})
    const { model } = await choose(
      vscode.window.showQuickPick(
        models.map((m) => ({
          label: label(m),
          description: m.experimental ? '实验性' : '',
          model: m,
        })),
        { title: '新建设备 · 选择型号' },
      ),
    )
    const version =
      model.versions.length === 1
        ? model.versions[0]
        : await choose(vscode.window.showQuickPick(model.versions, { title: '选择固件版本' }))
    const name =
      (
        await choose(
          vscode.window.showInputBox({
            title: '设备名称',
            value: label(model),
            prompt: '默认启用调试工具、自动配对与简体中文初始化。',
          }),
        )
      ).trim() || label(model)
    const source = await choose(
      vscode.window.showQuickPick(
        [
          { label: '使用缓存或下载固件', local: false },
          { label: '选择本地全量 OTA…', local: true },
        ],
        { title: '固件来源' },
      ),
    )
    const ota = source.local
      ? (await choose(vscode.window.showOpenDialog({ title: '选择全量 OTA', canSelectMany: false })))[0]
          .fsPath
      : undefined
    await this.refresh()
    let n = 1
    while (this.identifiers.has('device-' + n)) n++
    const id = 'device-' + n
    const output = this.client.output
    output.appendLine(`\n创建设备 · ${name} · 固件 ${version}`)
    return progress('创建设备 ' + name, async (_, status) => {
      const args = { id, name, board: model.board, version, ota }
      await this.client.createDevice(args, ({ message, live }) => {
        status.report({ message })
        if (!live) output.appendLine(`[${name}] ${message}`)
      })
      status.report({ message: '刷新设备列表' })
      await this.refresh()
      const device = this.items.find((d) => d.id === id)
      if (!device) throw new Error('无法读取新设备 ' + name)
      output.appendLine('已创建设备 · ' + name)
      return this.select(device)
    })
  }

  async configure(device: Device) {
    if (device.running) throw new Error('请先关闭设备，再修改配置。')
    const id = device.id
    const config = await this.client.call('device/config', { id })
    const services = { enabled: '已启用', disabled: '已停用', removed: '已移除' }
    const field = await choose(
      vscode.window.showQuickPick(
        [
          { label: '设备名称', description: device.name, key: 'name' },
          { label: '调试工具', description: services[config.debug_service], key: 'service' },
          {
            label: '首次自动初始化',
            description: config.development_setup?.language ?? '已关闭',
            key: 'language',
          },
        ],
        { title: '设备配置 · ' + device.name },
      ),
    )
    if (field.key === 'name') {
      const name = await choose(
        vscode.window.showInputBox({
          title: '设备名称',
          value: device.name,
          validateInput: (s) => (s.trim() ? undefined : '请输入设备名称'),
        }),
      )
      await this.client.call('device/configure', { id, name })
    } else if (field.key === 'service') {
      const service = await choose(
        vscode.window.showQuickPick(
          [
            { label: '启用调试工具', value: 'enabled' as const },
            { label: '停用调试工具', value: 'disabled' as const, description: '保留已保存的初始化选项' },
            { label: '移除调试工具', value: 'removed' as const, description: '同时清除自动初始化设置' },
          ],
          { title: '调试工具 · ' + device.name },
        ),
      )
      await this.client.call('device/configure', { id, service: service.value })
    } else {
      const language = await choose(
        vscode.window.showInputBox({
          title: '首次自动初始化 · ' + device.name,
          prompt: '输入语言代码（如 zh_CN）并启用调试工具，留空关闭自动初始化。',
          value: config.development_setup?.language || 'zh_CN',
        }),
      )
      await this.client.call('device/configure', {
        id,
        language: language.trim(),
        service: language.trim() ? 'enabled' : undefined,
      })
    }
    await this.refresh()
  }

  async remove(device: Device) {
    await choose(
      vscode.window.showWarningMessage(
        '删除设备「' + device.name + '」？',
        { modal: true, detail: '该设备的全部存档将被删除，无法恢复。' },
        '删除设备',
      ),
    )
    await this.client.call('device/delete', { id: device.id })
    if (this.selected === device.id) {
      this.selected = undefined
      await this.state.update('device', undefined)
    }
    await this.refresh()
  }

  async start(d: Device) {
    this.select(d)
    return progress('正在启动 ' + d.name, async () => {
      try {
        const status = await this.client.call('device/start', { id: d.id })
        if (status.fault) throw new Error(status.fault)
        return status
      } finally {
        await this.refresh()
      }
    })
  }

  async stop(d: Device) {
    await choose(vscode.window.showWarningMessage('关闭设备「' + d.name + '」？', { modal: true }, '关机'))
    if (this.selected === d.id) this.stopLogs()
    await progress('正在关机', async () => {
      const result = await this.client.call('device/stop', { id: d.id })
      await this.refresh()
      if (!result.stopped) throw new Error(result.reason)
    })
  }

  async session(d: Device): Promise<{ ref: Session; state: State }> {
    let state = await this.client.call('device/status', { id: d.id })
    if (!state.running) {
      await choose(vscode.window.showInformationMessage('「' + d.name + '」已关机。', '开机并继续'))
      state = await this.start(d)
    }
    if (state.fault) throw new Error(state.fault)
    if (!state.session) throw new Error('设备尚未建立运行会话')
    return { ref: { id: d.id, session: state.session }, state }
  }

  async screenshot(d: Device) {
    const { ref } = await this.session(d)
    const file = await choose(
      vscode.window.showSaveDialog({ title: '保存设备截图', filters: { PNG: ['png'] } }),
    )
    await this.client.call('device/screenshot', { ...ref, path: file.fsPath })
    await vscode.commands.executeCommand('vscode.open', file)
  }

  async installFile(uri?: vscode.Uri) {
    const file =
      uri ??
      (
        await choose(
          vscode.window.showOpenDialog({
            title: '安装已有产物',
            filters: { 'Vela 安装包': ['rpk', 'face', 'bin', 'canopus'] },
          }),
        )
      )[0]
    const types: Record<string, Kind> = {
      '.rpk': 'quickapp',
      '.face': 'watchface',
      '.bin': 'watchface',
      '.canopus': 'canopus',
    }
    const kind = types[path.extname(file.fsPath).toLowerCase()]
    if (!kind) throw new Error('请选择 RPK、表盘或 Canopus 模块文件')
    const device = await this.pick()
    await choose(
      vscode.window.showInformationMessage(
        '将 ' + path.basename(file.fsPath) + ' 安装到「' + device.name + '」？',
        '安装',
      ),
    )
    await this.deploy(device, { kind, path: file.fsPath, target: null }, false)
  }

  async deploy(d: Device, artifact: Artifact, run: boolean) {
    const { ref, state } = await this.session(d)
    const { kind } = artifact
    const out = this.client.output
    out.appendLine('安装到 ' + d.name + ' · ' + artifact.path)
    const receipt = await progress('安装到 ' + d.name, () =>
      this.client.call('device/install', { ...ref, kind, path: artifact.path }),
    )
    const resource = receipt.resource
    const stateText = {
      confirmed: '已确认安装',
      accepted: '设备已接收，尚未确认安装版本',
      skipped: '内容相同，已跳过安装',
    }[receipt.status]
    let text = resource + ' · ' + stateText
    let notify = receipt.rebootRequired || receipt.status === 'accepted'
    if (receipt.rebootRequired) text += '，需要重启设备'
    else if (kind === 'watchface' && receipt.current) text += '，已是当前表盘'
    else if (run) {
      out.appendLine(text)
      const action = {
        quickapp: state.tools ? '重新启动应用' : '启动应用',
        watchface: '切换表盘',
        canopus: '激活模块',
      }[kind]
      if (receipt.status === 'accepted') {
        await choose(vscode.window.showWarningMessage(text + '，继续可能运行旧版本。', '继续' + action))
      }
      const result = await progress(action, () =>
        this.client.call('device/launch', {
          ...ref,
          kind,
          resource,
          restart: kind === 'quickapp' && state.tools,
        }),
      )
      const confirmed = { quickapp: '应用已运行', watchface: '已切换表盘', canopus: '模块已激活' }[kind]
      text =
        resource +
        ' · ' +
        (result.rebootRequired
          ? '需要重启设备'
          : result.status === 'confirmed'
            ? confirmed
            : result.status === 'sent'
              ? '启动请求已发送'
              : '设备已接收，尚未确认激活')
      if (result.pid != null) text += ' · PID ' + result.pid
      notify = result.rebootRequired || result.status === 'accepted'
    }
    out.appendLine(text)
    void vscode.commands.executeCommand('velalab.refreshResources')
    if (notify) void vscode.window.showInformationMessage(text)
    else vscode.window.setStatusBarMessage(text, 4500)
    if (
      run &&
      kind === 'quickapp' &&
      state.tools &&
      !receipt.rebootRequired &&
      this.current?.id === d.id &&
      !this.stream
    ) {
      await this.follow(d, 'quickapp', ref)
    }
  }

  async logs(d: Device) {
    const source = (
      await choose(
        vscode.window.showQuickPick(
          (Object.keys(sources) as Source[]).map((source) => ({ label: sources[source], source })),
          { title: '跟随设备日志 · ' + d.name },
        ),
      )
    ).source
    const { ref, state } = await this.session(d)
    if (!state.tools) {
      void vscode.window.showInformationMessage('请先关机，在设备右键菜单的「设备配置」中启用调试工具。')
      return
    }
    return this.follow(d, source, ref)
  }

  private async follow(d: Device, source: Source, ref: Session) {
    this.select(d)
    this.stopLogs()
    const stream = (this.stream = new vscode.CancellationTokenSource())
    void vscode.commands.executeCommand('setContext', 'velalab.logging', true)
    this.log.show(true)
    this.log.appendLine('\n── ' + d.name + ' · ' + sources[source] + ' ──')
    let cursor: unknown
    const read = async () => {
      if (this.stream !== stream) return
      try {
        const batch = await this.client.call('device/logs', { ...ref, source, cursor }, stream.token)
        if (this.stream !== stream) return
        if (batch.gap) this.log.appendLine('… 无法确认日志续读位置，部分记录可能重复或缺失 …')
        if (batch.truncated) this.log.appendLine('… 较早的记录已截断 …')
        if (batch.entries.length)
          this.log.appendLine(
            batch.entries
              .map(
                (e) =>
                  [e.time, e.task, e.level, e.tag]
                    .filter((x) => x != null)
                    .map((v) => '[' + v + ']')
                    .join(' ') +
                  ' ' +
                  e.message,
              )
              .join('\n'),
          )
        cursor = batch.cursor
        setTimeout(read, 500)
      } catch (e) {
        if (this.stream !== stream) return
        this.log.appendLine(message(e))
        this.stopLogs()
      }
    }
    await read()
  }

  stopLogs() {
    if (!this.stream) return
    this.stream.cancel()
    this.stream.dispose()
    this.stream = undefined
    this.log.appendLine('── 已停止跟随 ──')
    void vscode.commands.executeCommand('setContext', 'velalab.logging', false)
  }

  dispose() {
    this.stopLogs()
    this.log.dispose()
  }
}
