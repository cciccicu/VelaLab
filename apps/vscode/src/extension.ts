import * as path from 'node:path'
import * as vscode from 'vscode'
import { Device, Project, kinds } from './api'
import { Client, message } from './client'
import { Devices } from './devices'
import { Projects, entries, projectName } from './projects'
import { List } from './ui'
import { Workbench } from './workbench'
import { Terminals } from './terminals'
import { registerHardware } from './hardware'
import { registerInspector } from './inspector'
import { registerResources } from './resources'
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
  const devices = new Devices(client, workspaceState, () => {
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
      item.tooltip = d.model + ' · 固件 ' + d.version
      item.contextValue = d.running ? 'running' : 'stopped'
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
  subscriptions.push(workspace, terminals, devices, client, projectList, deviceList, projectView, deviceView)
  registerPreview(workspace)
  registerInspector(workspace)
  registerResources(workspace)
  registerHardware(workspace)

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
      target.text = '$(device-mobile) ' + (d?.name || '选择设备')
      target.tooltip = d
        ? d.model + ' · ' + (d.running ? '运行中' : '已关机') + '\n切换目标设备'
        : '选择目标设备'
      entry.show()
      target.show()
    } else {
      entry.hide()
      target.hide()
    }
  }

  async function refreshProjects() {
    if (!available) return
    try {
      await projects.refresh()
      projectView.message = undefined
    } catch (e) {
      projects.items = []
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
      devices.stopLogs()
      projects.items = []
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
    register<Device>(id, async (arg) => fn(arg?.board ? arg : await devices.pick()))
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
  deviceAction('deleteDevice', (d) => devices.remove(d))
  deviceAction('start', async (d) => {
    await revealPreview(d)
    await devices.start(d)
  })
  deviceAction('wake', async (d) => client.call('device/wake', (await devices.session(d)).ref))
  for (const tool of ['nsh', 'gdb', 'uart'] as const) {
    deviceAction(tool, async (d) => {
      const { ref, state } = await devices.session(d)
      if (tool === 'nsh' && !state.tools) throw new Error('请先关机，在「设备配置」中启用调试工具。')
      await terminals.open(tool, d, ref)
    })
  }
  deviceAction('stop', (d) => devices.stop(d))
  deviceAction('screenshot', (d) => devices.screenshot(d))
  deviceAction('logs', (d) => devices.logs(d))
  register('stopLogs', () => devices.stopLogs())
  register<vscode.Uri>('install', (uri) => devices.installFile(uri instanceof vscode.Uri ? uri : undefined))
  register('output', () => client.output.show())

  let timer: NodeJS.Timeout | undefined
  const schedule = () => {
    clearTimeout(timer)
    timer = setTimeout(refreshProjects, 300)
  }
  const watcher = vscode.workspace.createFileSystemWatcher('**/' + entries)
  subscriptions.push(
    watcher,
    watcher.onDidCreate(schedule),
    watcher.onDidDelete(schedule),
    watcher.onDidChange((uri) => {
      if (path.basename(uri.fsPath) !== 'app.ux') schedule()
    }),
    { dispose: () => clearTimeout(timer) },
    vscode.workspace.onDidChangeWorkspaceFolders(schedule),
    vscode.window.onDidChangeActiveTextEditor(render),
    vscode.window.onDidChangeWindowState((s) => {
      if (s.focused && (devices.current || deviceView.visible)) void refreshDevices()
    }),
    deviceView.onDidChangeVisibility((e) => {
      if (e.visible) void refreshDevices()
    }),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (!e.affectsConfiguration('velalab.installRoot')) return
      devices.stopLogs()
      workspace.select()
      client.disconnect()
      projects.items = []
      devices.items = []
      void perform(refresh)
    }),
  )
  return perform(refresh)
}
