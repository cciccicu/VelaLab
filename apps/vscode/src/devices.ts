import * as vscode from 'vscode'
import * as path from 'node:path'
import type { OpenPanel } from './panels'
import type { WorkspaceProject } from './projects'
import { Artifact, CreateDevice, Device, Kind, kinds, Preset, Session, State } from './api'
import { configureOfficial } from './official'
import { Client } from './client'
import { choose, progress } from './ui'

const cleanName = (text: string, board: string) => text.replace(' (' + board.toUpperCase() + ')', '')
const label = (item: Preset) => cleanName(item.name, item.board)
const canopusLabel = (supported: boolean) => supported ? '支持 Canopus' : '不支持 Canopus'

function presetDescription(model: Preset, variants = [model]) {
  const supported = variants.some((m) => m.canopusVersions.length > 0)
  const partial = supported && variants.some((m) => m.canopusVersions.length < m.versions.length)
  const status = partial ? '部分固件支持 Canopus' : canopusLabel(supported)
  const tags = [model.experimental ? '实验性支持' : '', model.localFirmwareOnly ? '仅本地固件' : ''].filter(Boolean)
  return [status, ...tags].join(' · ')
}

export class Devices {
  items: Device[] = []
  private selected?: string
  private identifiers = new Set<string>()
  private generation = 0

  constructor(
    private client: Client,
    private state: vscode.Memento,
    private openPanel: OpenPanel,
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
      if (!this.selected && this.items.length === 1) this.selected = this.items[0].id
    }
    this.changed()
  }

  select(device: Device) {
    this.selected = device.id
    void this.state.update('device', device.id)
    this.changed()
    return device
  }

  async pick(force = false, kind?: Kind): Promise<Device> {
    const firmwareOnly = kind === 'canopus' || kind === 'watchface'
    const supported = (d: Device) => !firmwareOnly || d.board !== 'official'
    if (!force && this.current && supported(this.current)) return this.current
    await this.refresh()
    if (!force && this.current && supported(this.current)) return this.current
    const options = this.items.filter(supported).map((d) => ({
      label: d.name,
      description: [d === this.current && '当前', d.running ? '运行中' : '已关机', d.version].filter(Boolean).join(' · '),
      detail: [d.name !== d.model && d.model, d.board, d.id].filter(Boolean).join(' · '),
      device: d,
    }))
    const pick = await choose(
      vscode.window.showQuickPick([...options, { label: '$(add) 新建设备…', device: undefined }], {
        title: firmwareOnly ? kinds[kind] + ' · 选择真机固件模拟器' : '选择模拟器',
        placeHolder: '按设备名称、型号、固件版本或实例 ID 查找',
        matchOnDescription: true,
        matchOnDetail: true,
      }),
    )
    return pick.device ? this.select(pick.device) : await this.create(firmwareOnly)
  }

  private nextId() {
    let n = 1
    while (this.identifiers.has('device-' + n)) n++
    return 'device-' + n
  }

  async clone(d: Device) {
    const name = (await choose(vscode.window.showInputBox({
      title: '克隆设备 · ' + d.name, value: d.name + ' 副本',
      validateInput: (value) => value.trim() ? undefined : '请输入设备名称',
    }))).trim()
    await this.refresh()
    const destination = this.nextId()
    await progress('正在复制设备存档', () => this.client.call('device/clone', { id: d.id, name, destination }))
    await this.refresh()
    const copy = this.items.find((item) => item.id === destination)
    if (copy) this.select(copy)
  }

  async reset(d: Device) {
    const choice = await choose(vscode.window.showWarningMessage('恢复「' + d.name + '」的出厂设置？', {
      modal: true, detail: '将清除设备存档，使用当前版本的固件重新制备。此操作不可撤销。',
    }, '清除并重置', '用本地全量包重置…'))
    const ota = choice === '用本地全量包重置…'
      ? (await choose(vscode.window.showOpenDialog({ title: '选择相同版本的原厂全量包', canSelectMany: false })))[0].fsPath
      : undefined
    const warning = await progress('正在重置设备', () => this.client.call('device/reset', { id: d.id, ota }))
    await this.refresh()
    if (warning) void vscode.window.showWarningMessage('已重置，但清理旧文件失败 · ' + warning)
  }

  async firmwareCache() {
    const [cache, models] = await Promise.all([this.client.call('device/cache', {}), this.client.call('device/presets', {})])
    const size = (n: number) => (n / 1048576).toFixed(1) + ' MiB'
    const files = Object.entries(cache.files).filter(([, row]) => row.state !== 'missing')
    if (!files.length) return vscode.window.showInformationMessage('暂无固件缓存')
    const { row, label } = await choose(vscode.window.showQuickPick(files.map(([file, row]) => ({
      label: [...new Set(row.versions.map(({ board, version }) => (models.find((m) => m.board === board)?.name || board) + ' · ' + version))].join('、'),
      description: size(row.cached_bytes) + (row.managed ? '' : ' · 非托管'), detail: file, row,
    })), { title: '固件缓存 · ' + size(cache.cached_bytes), placeHolder: '选择要删除的托管下载包' }))
    if (!row.managed) return vscode.window.showInformationMessage('非托管文件，已保留。')
    await choose(vscode.window.showWarningMessage('删除固件下载包？', { modal: true, detail: label + '。设备存档不会受影响。' }, '删除'))
    const result = await progress('清理固件缓存', () => this.client.call('device/removeFirmware', row.versions[0]))
    if (result.marker_error) return vscode.window.showWarningMessage('已删除，清理缓存记录失败 · ' + result.marker_error)
    void vscode.window.showInformationMessage(result.result === 'removed' ? '已删除固件下载包' : result.result === 'protected' ? '文件受保护，已保留' : '下载包已不存在')
  }

  async canopus(d: Device, project: WorkspaceProject) {
    const { action, label } = await choose(vscode.window.showQuickPick([
      { label: '查询固件目标', action: 'resolve' },
      { label: '检查运行环境', action: 'probe' },
      { label: '准备工程', action: 'prepare_project', detail: '检查内置开发版管理器，下载工程缺少的工具' },
      { label: '首次部署并启用', action: 'develop', detail: '启动开发版管理器、构建并激活新模块' },
    ], { title: 'Canopus 开发 · ' + d.name }))
    const request = action === 'develop' || action === 'prepare_project'
      ? { action, ...(await project.canopusProject()), prepare_tools: true }
      : { action }
    if (action === 'develop' || action === 'probe') await this.session(d)
    const report = await progress(label + ' · ' + d.name, () =>
      this.client.call('device/canopusDevelopment', { id: d.id, request }),
    )
    this.client.output.appendLine(JSON.stringify(report, null, 2))
    if (report.active && this.current?.id === d.id) void vscode.commands.executeCommand('velalab.refreshResources')
    const result = report.active ? '模块已激活' : report.prepared ? '工程已准备好' : report.target_id
    if (!result) return this.client.output.show(true)
    void vscode.window.showInformationMessage(d.name + ' · ' + result, '查看详情').then((choice) => {
      if (choice) this.client.output.show(true)
    })
  }

  async create(firmwareOnly = false) {
    const type = !firmwareOnly && await choose(vscode.window.showQuickPick([
      { label: '真机固件模拟器', detail: '运行目标机型的原厂固件，建议用于日常调试。', official: false },
      { label: '官方模拟器（不建议使用）', detail: '仅支持快应用，不支持 Canopus。通用 SDK 镜像的系统接口和外设行为可能与目标机型不同。', official: true },
    ], { title: '新建设备 · 选择模拟器类型' }))
    if (type && type.official) {
      const args = await configureOfficial(this.client)
      await this.refresh()
      let n = 1
      while (this.identifiers.has('official/sdk-' + n)) n++
      return this.finishCreate({ ...args, id: 'official/sdk-' + n })
    }
    const models = await this.client.call('device/presets', {})
    const variantsOf = (product: Preset) => models.filter((m) => m.variant.primary === product.board)
    const { product } = await choose(
      vscode.window.showQuickPick(
        models.filter((m) => m.board === m.variant.primary).map((product) => ({
          label: label(product),
          description: presetDescription(product, variantsOf(product)),
          product,
        })),
        { title: '新建设备 · 选择型号' },
      ),
    )
    const variants = variantsOf(product)
    let model = product
    if (variants.length > 1) {
      const option = (m: Preset) => ({
        label: m.variant.label,
        description: presetDescription(m),
        detail: m.versions.length === 1 ? m.quickAppNotes[m.versions[0]] : undefined,
        model: m,
      })
      const extra = variants.filter((m) => m.variant.advanced).map(option)
      const common = variants.filter((m) => !m.variant.advanced).map(option)
      const selected = await choose(vscode.window.showQuickPick(
        [...common, ...(extra.length ? [{ label: '更多地区版和限定版…', model: undefined }] : [])],
        { title: label(product) + ' · 选择设备版本' },
      ))
      model = selected.model ?? (await choose(vscode.window.showQuickPick(extra, {
        title: label(product) + ' · 特殊版本',
      }))).model
    }
    const version =
      model.versions.length === 1
        ? model.versions[0]
        : (await choose(vscode.window.showQuickPick(
            model.versions.map(label => ({
              label,
              description: canopusLabel(model.canopusVersions.includes(label)),
              detail: model.quickAppNotes[label],
            })),
            { title: label(model) + ' · 选择固件版本' },
          ))).label
    const name =
      (
        await choose(
          vscode.window.showInputBox({
            title: '设备名称 · ' + version + ' · ' + canopusLabel(model.canopusVersions.includes(version)),
            value: label(model),
            prompt: [model.quickAppNotes[version], '默认启用调试工具、自动配对与简体中文初始化。'].filter(Boolean).join(' · '),
          }),
        )
      ).trim() || label(model)
    const source = model.localFirmwareOnly
      ? { local: true }
      : await choose(
          vscode.window.showQuickPick(
            [
              { label: '使用缓存或下载固件', local: false },
              { label: '选择本地全量 OTA…', local: true },
            ],
            { title: '固件来源' },
          ),
        )
    const ota = source.local
      ? (await choose(vscode.window.showOpenDialog({
          title: model.localFirmwareOnly ? '选择全量 OTA（该机型仅支持本地导入）' : '选择全量 OTA',
          canSelectMany: false,
        })))[0]
          .fsPath
      : undefined
    await this.refresh()
    return this.finishCreate({ id: this.nextId(), name, board: model.board, version, ota })
  }

  private async finishCreate(args: CreateDevice) {
    const { name, version, id } = args
    const output = this.client.output
    output.appendLine(`\n创建设备 · ${name} · ${version}`)
    return progress('创建设备 ' + name, async (_, status) => {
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
    const device = await this.pick(false, kind)
    await choose(
      vscode.window.showInformationMessage(
        '将 ' + path.basename(file.fsPath) + ' 安装到「' + device.name + '」？',
        '安装',
      ),
    )
    await this.deploy(device, { kind, path: file.fsPath, target: null }, false)
  }

  async deploy(d: Device, artifact: Artifact, run: boolean) {
    if (d.board === 'official' && artifact.kind !== 'quickapp') throw new Error('官方模拟器仅支持快应用')
    const { ref, state } = await this.session(d)
    const { kind } = artifact
    const out = this.client.output
    out.appendLine('安装到 ' + d.name + ' · ' + artifact.path)
    const receipt = await progress('安装到 ' + d.name + ' · ' + path.basename(artifact.path), () =>
      this.client.call('device/install', { ...ref, kind, path: artifact.path }),
    )
    const resource = receipt.resource
    const stateText = {
      confirmed: '已确认安装',
      accepted: '设备已接收，尚未确认安装版本',
      skipped: '内容相同，已跳过安装',
    }[receipt.status]
    let launchedPid: number | undefined
    const prefix = d.name + ' · ' + resource + ' · '
    let text = prefix + stateText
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
      const result = await progress(action + ' · ' + d.name + ' · ' + resource, () =>
        this.client.call('device/launch', {
          ...ref,
          kind,
          resource,
          restart: kind === 'quickapp' && state.tools,
        }),
      )
      const confirmed = { quickapp: '应用已运行', watchface: '已切换表盘', canopus: '模块已激活' }[kind]
      text =
        prefix +
        (result.rebootRequired
          ? '需要重启设备'
          : result.status === 'confirmed'
            ? confirmed
            : result.status === 'sent'
              ? '启动请求已发送'
              : '设备已接收，尚未确认激活')
      launchedPid = result.pid
      if (result.pid != null) text += ' · PID ' + result.pid
      notify = result.rebootRequired || result.status === 'accepted'
    }
    out.appendLine(text)
    if (this.current?.id === d.id) void vscode.commands.executeCommand('velalab.refreshResources')
    if (notify) void vscode.window.showWarningMessage(text)
    else vscode.window.setStatusBarMessage(text, 4500)
    if (run && kind === 'quickapp' && state.tools && !receipt.rebootRequired && this.current?.id === d.id) {
      await this.openPanel('logView', { source: 'quickapp', task: launchedPid, automatic: true })
    }
  }
}
