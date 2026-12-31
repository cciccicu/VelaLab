import * as path from 'node:path'
import * as vscode from 'vscode'
import { Device, Project, kinds } from './api'
import { Client, message } from './client'
import { debugOfficial } from './official'
import { Devices } from './devices'
import { Projects, projectName } from './projects'
import { List } from './ui'
import { Workbench } from './workbench'
import { Terminals } from './terminals'
import { registerHardware } from './hardware'
import { registerInspector } from './inspector'
import { registerResources } from './resources'
import { registerFiles } from './files'
import { registerPanels } from './panels'
import { registerPreview } from './preview'

const prefix = 'velalab.'
const set = (key: string, value: unknown) => vscode.commands.executeCommand('setContext', prefix + key, value)
const command = (key: string, arg: unknown) => ({ command: prefix + key, title: '选择', arguments: [arg] })

export function activate(context: vscode.ExtensionContext) {
  const { subscriptions, workspaceState } = context
  const client = new Client(
    context.extensionMode === vscode.ExtensionMode.Development
      ? path.resolve(context.extensionPath, '../..')
      : undefined,
  )
  const projects = new Projects(client, workspaceState, render)
  const workspace = new Workbench(context, client, register, render)
  const openPanel = registerPanels(workspace, registerHardware(workspace))
  const devices = new Devices(client, workspaceState, openPanel, () => {
    workspace.select(devices.current)
    render()
  })
  const terminals = new Terminals(client)

  const projectList = new List<Project>(
    () => projects.items,
    (p) => {
      const item = new vscode.TreeItem(projectName(p))
      item.id = p.entry
      const active = projects.current() === p
      const location = vscode.workspace.asRelativePath(p.entry)
      const icon = { quickapp: 'package', watchface: 'clock', canopus: 'circuit-board' }[p.kind]
      item.iconPath = new vscode.ThemeIcon(active ? 'check' : icon)
      item.description = [kinds[p.kind], projects.summary(p), projects.items.length > 1 && location]
        .filter(Boolean)
        .join(' · ')
      item.tooltip = p.entry
      item.contextValue = p.kind
      item.command = command('selectProject', p)
      return item
    },
  )
  const deviceList = new List<Device>(
    () => devices.items,
    (d) => {
      const item = new vscode.TreeItem(d.name)
      item.id = d.id
      item.description = (d.running ? '运行中' : '已关机') + ' · ' + d.version
      item.tooltip = d.model + (d.board === 'official' ? ' · 镜像 ' : ' · 固件 ') + d.version
      item.contextValue = (d.board === 'official' ? 'official-' : '') + (d.running ? 'running' : 'stopped')
      item.iconPath = new vscode.ThemeIcon(devices.current === d ? 'check' : 'device-mobile')
      item.command = command('selectDevice', d)
      return item
    },
  )
  const projectView = vscode.window.createTreeView('velalab.projects', { treeDataProvider: projectList })
  const deviceView = vscode.window.createTreeView('velalab.devices', { treeDataProvider: deviceList })
  function status(key: string, priority: number) {
    const item = vscode.window.createStatusBarItem(prefix + key, vscode.StatusBarAlignment.Left, priority)
    item.command = prefix + key
    subscriptions.push(item)
    return item
  }
  const entry = status('selectProject', 45)
  const target = status('selectDevice', 44)
  let available = false
  subscriptions.push(workspace, terminals, client, projectList, deviceList, projectView, deviceView)
  registerPreview(workspace)
  registerInspector(workspace)
  registerResources(workspace, registerFiles(workspace), openPanel)

  function render() {
    const p = projects.current()
    const d = devices.current
    projectList.refresh()
    deviceList.refresh()
    void set('hasProject', !!p)
    void set('ready', available)
    void set('selected', !!d)
    void set('running', !!d?.running)
    if (projects.items.length && available) {
      entry.text =
        '$(layers) ' + (p ? [projectName(p), projects.summary(p)].filter(Boolean).join(' · ') : '选择工程')
      entry.tooltip = p ? p.entry + '\n切换工程入口' : '选择 Vela 工程'
      entry.show()
    } else entry.hide()
    if (available && (devices.items.length || projects.items.length)) {
      target.text = '$(device-mobile) ' + (d?.name || '选择设备')
      target.tooltip = d
        ? d.model + ' · ' + (d.running ? '运行中' : '已关机') + '\n切换目标设备'
        : '选择目标设备'
      target.show()
    } else target.hide()
  }

  async function refreshProjects(folder?: vscode.WorkspaceFolder) {
    if (!available) return
    try {
      await projects.refresh(folder)
      projectView.message = undefined
    } catch (e) {
      projectView.message = message(e)
      client.output.appendLine(message(e))
      render()
    }
  }
  async function refreshDevices() {
    if (!available) return
    try {
      await devices.refresh()
      deviceView.message = undefined
    } catch (e) {
      deviceView.message = message(e)
      client.output.appendLine(message(e))
    }
  }
  async function refresh() {
    workspace.select()
    available = await client.discover()
    if (!available) {
      projects.clear()
      devices.items = []
    }
    render()
    await Promise.all([refreshProjects(), refreshDevices()])
  }

  async function perform<T>(job: () => Promise<T> | T) {
    try {
      return await job()
    } catch (e) {
      if (e instanceof vscode.CancellationError) {
        client.output.appendLine('已取消')
        return
      }
      const details = message(e)
      client.output.appendLine(details)
      const action = available ? '查看输出' : '选择安装目录'
      void vscode.window.showErrorMessage(details.split('\n')[0].slice(0, 200), action).then((choice) => {
        if (!choice) return
        if (available) client.output.show(true)
        else void vscode.commands.executeCommand(prefix + 'configure')
      })
    }
  }

  function register<T>(id: string, fn: (arg?: T) => unknown) {
    subscriptions.push(vscode.commands.registerCommand(prefix + id, (arg?: T) => perform(() => fn(arg))))
  }

  async function revealPreview(device: Device) {
    devices.select(device)
    await vscode.commands.executeCommand('velalab.preview.focus', { preserveFocus: true })
  }
  function projectAction(id: string, fn: (p: Project) => unknown) {
    register<Project | vscode.Uri>(id, async (arg) => {
      const p = arg && !(arg instanceof vscode.Uri) ? arg : await projects.pick(false, arg)
      return fn(p)
    })
  }
  function deviceAction(id: string, fn: (d: Device) => unknown) {
    register<Device>(id, async (arg) => {
      const d = arg?.board ? arg : await devices.pick()
      if (d.board === 'official' && ['deviceSettings','cloneDevice','resetDevice','canopusDevelopment','wake','display','gdb','uart'].includes(id))
        throw new Error('此操作仅适用于真机固件模拟器')
      return fn(d)
    })
  }
  register('configure', () => client.configure())
  register('refresh', refresh)
  register('newProject', () => projects.create())
  register<Project>('selectProject', (p) => (p ? projects.select(p) : projects.pick(true)))
  projectAction('buildOptions', (p) => projects.configure(p))
  projectAction('tools', (p) => projects.tools(p))

  let building = false
  for (const action of ['build', 'release', 'buildInstall', 'run']) {
    projectAction(action, async (p) => {
      if (building) {
        void vscode.window.showInformationMessage('当前窗口正在构建或部署，请等待操作完成。')
        return
      }
      if (action === 'release' && p.kind !== 'quickapp') {
        void vscode.window.showInformationMessage('表盘和 Canopus 默认按发布模式构建。')
        return
      }
      building = true
      try {
        const d = action === 'run' || action === 'buildInstall' ? await devices.pick() : undefined
        const artifact = await projects.build(p, action === 'release')
        if (d) {
          if (action === 'run') await revealPreview(d)
          await devices.deploy(d, artifact, action === 'run')
        } else
          void vscode.window
            .showInformationMessage('构建完成 · ' + path.basename(artifact.path), '显示文件')
            .then((choice) => {
              if (choice)
                void vscode.commands.executeCommand('revealFileInOS', vscode.Uri.file(artifact.path))
            })
        return artifact
      } finally {
        building = false
      }
    })
  }

  register('newDevice', async () => revealPreview(await devices.create()))
  register<Device>('selectDevice', async (d) => revealPreview(d?.board ? d : await devices.pick(true)))
  deviceAction('showPreview', revealPreview)
  deviceAction('deviceSettings', async (d) => {
    await devices.configure(d)
    if (d.id === devices.current?.id) workspace.select(devices.current, true)
  })
  deviceAction('officialDebug', async (d) => {
    if (d.board !== 'official') throw new Error('请先选择官方模拟器')
    devices.select(d)
    const { ref, state } = await devices.session(d)
    await debugOfficial(client, d, ref, state)
  })
  register('officialConsole', () => client.officialConsole())
  register('firmwareCache', () => devices.firmwareCache())
  deviceAction('cloneDevice', (d) => devices.clone(d))
  deviceAction('resetDevice', async (d) => {
    await devices.reset(d)
    if (devices.current?.id === d.id) workspace.select(devices.current, true)
  })
  deviceAction('canopusDevelopment', (d) => devices.canopus(d))
  deviceAction('deleteDevice', (d) => devices.remove(d))
  deviceAction('start', async (d) => {
    await revealPreview(d)
    await devices.start(d)
  })
  deviceAction('wake', async (d) => client.call('device/wake', (await devices.session(d)).ref))
  deviceAction('display', async (d) => {
    const item = await vscode.window.showQuickPick([
      { label: '关闭屏幕', step: { type: 'screen_off' } },
      { label: '开启调试常亮', step: { type: 'keep_awake', enabled: true } },
      { label: '恢复自动熄屏', step: { type: 'keep_awake', enabled: false } },
    ], { title: '屏幕控制' })
    if (item) await client.call('device/actions', { ...(await devices.session(d)).ref, steps: [item.step] })
  })
  for (const tool of ['nsh', 'gdb', 'uart'] as const) {
    deviceAction(tool, async (d) => {
      const { ref, state } = await devices.session(d)
      if (tool === 'nsh' && !state.official && !state.tools) throw new Error('请先关机，在「设备配置」中启用调试工具。')
      await terminals.open(tool, d, ref)
    })
  }
  deviceAction('stop', (d) => devices.stop(d))
  deviceAction('screenshot', (d) => devices.screenshot(d))
  const panels = {
    logs: 'logView',
    showPhone: 'phone',
    showDiagnostics: 'diagnostics',
    showSystem: 'system',
    showActions: 'actions',
    showControls: 'controls',
  } as const
  for (const [command, panel] of Object.entries(panels))
    deviceAction(command, async (d) => {
      if (devices.current?.id !== d.id) devices.select(d)
      await openPanel(panel)
    })
  register<string>('editInput', (type) => openPanel('controls', { type }))
  deviceAction('gdbScript', async (d) => {
    const { ref } = await devices.session(d)
    const script = await client.call('terminal/gdb', ref)
    await vscode.window.showTextDocument(
      await vscode.workspace.openTextDocument({ content: script, language: 'plaintext' }),
      { preview: true },
    )
  })
  register('activeDebugger', () => terminals.showDebugger())
  register<vscode.Uri>('install', (uri) => devices.installFile(uri instanceof vscode.Uri ? uri : undefined))
  register('output', () => client.output.show())

  function watchFolder(folder: vscode.WorkspaceFolder) {
    // A slash in a RelativePattern would turn this into a recursive watcher.
    const patterns = [
      new vscode.RelativePattern(folder, '{velalab.json,manifest.json,app.ux,*.vwf,*.fprj,manifest.xml,wfDef.json,Canopus.toml,Canopus.*.toml,src,resources}'),
      new vscode.RelativePattern(vscode.Uri.joinPath(folder.uri, 'src'), '{manifest.json,app.ux}'),
      new vscode.RelativePattern(vscode.Uri.joinPath(folder.uri, 'resources'), 'manifest.xml'),
    ]
    let timer: NodeJS.Timeout | undefined
    const schedule = () => {
      clearTimeout(timer)
      timer = setTimeout(() => void refreshProjects(folder), 300)
    }
    const watchers = patterns.map((pattern) => {
      const watcher = vscode.workspace.createFileSystemWatcher(pattern)
      watcher.onDidCreate(schedule)
      watcher.onDidDelete(schedule)
      watcher.onDidChange((uri) => {
        if (path.basename(uri.fsPath) !== 'app.ux') schedule()
      })
      return watcher
    })
    return vscode.Disposable.from(...watchers, { dispose: () => clearTimeout(timer) })
  }

  let watchers = (vscode.workspace.workspaceFolders ?? []).map(watchFolder)
  subscriptions.push(
    { dispose: () => watchers.forEach((watcher) => watcher.dispose()) },
    vscode.workspace.onDidChangeWorkspaceFolders(() => {
      watchers.forEach((watcher) => watcher.dispose())
      watchers = (vscode.workspace.workspaceFolders ?? []).map(watchFolder)
      void refreshProjects()
    }),
    vscode.window.onDidChangeActiveTextEditor(render),
    vscode.window.onDidChangeWindowState((s) => {
      if (s.focused && (devices.current || deviceView.visible)) void refreshDevices()
    }),
    deviceView.onDidChangeVisibility((e) => {
      if (e.visible) void refreshDevices()
    }),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (!e.affectsConfiguration('velalab.installRoot')) return
      workspace.select()
      client.disconnect()
      projects.clear()
      devices.items = []
      void perform(refresh)
    }),
  )
  return perform(refresh)
}
