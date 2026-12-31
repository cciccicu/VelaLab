import * as vscode from 'vscode'
import { kinds, type Kind, type Session } from './api'
import { message } from './client'
import type { registerFiles } from './files'
import type { OpenPanel } from './panels'
import { progress } from './ui'
import type { Workbench } from './workbench'

type App = {
  name: string | null
  package: string
  running: boolean | null
  pid: number | null
  program_version: number | null
  registered_version: number | null
  pages: string[]
}
type Face = { id: string; title: string | null; version_code: number | null; current: boolean | null }
type Module = { id: string; version: number; state_name: string; slot: number; update_pending: boolean }
type Result = { status: 'confirmed' | 'accepted'; rebootRequired: boolean | null }
const actions = {
  launchApp: '启动',
  restartApp: '重启',
  stopApp: '停止',
  setFace: '切换',
  activateModule: '激活',
  uninstallResource: '卸载',
}
type Action = keyof typeof actions

export type ResourceMethods = {
  'device/inspect/apps': [Session, { apps: App[]; issues: Record<string, { message: string }> }]
  'device/inspect/faces': [Session, Face[]]
  'device/inspect/modules': [Session, Module[]]
  'device/inspect/stop': [Session & { resource: string }, 'stopped' | 'already_stopped']
  'device/inspect/uninstall': [Session & { kind: Kind; resource: string }, Result]
}

class Group extends vscode.TreeItem {
  constructor(
    readonly kind: Kind,
    readonly ref: Session,
  ) {
    super(
      kinds[kind],
      kind === 'quickapp'
        ? vscode.TreeItemCollapsibleState.Expanded
        : vscode.TreeItemCollapsibleState.Collapsed,
    )
    this.id = kind
    this.iconPath = new vscode.ThemeIcon(
      { quickapp: 'package', watchface: 'clock', canopus: 'circuit-board' }[kind],
    )
  }
}

class Resource extends vscode.TreeItem {
  constructor(
    readonly group: Group,
    readonly key: string,
    readonly title: string,
    context: string,
    status: string,
    details: Record<string, number | string | null>,
  ) {
    super(title)
    this.id = group.kind + ':' + key
    this.contextValue = context
    this.description = status
    this.iconPath = new vscode.ThemeIcon(
      context === 'currentFace' ? 'check' : context === 'runningApp' ? 'play' : 'symbol-file',
    )
    const info = Object.entries(details).filter(([, value]) => value != null && value !== '')
    this.tooltip = [key, status, ...info.map(([label, value]) => label + '  ' + value)].join('\n')
  }
}

const moduleState: Record<string, string> = {
  discovered: '已发现',
  verified: '已校验',
  installed: '已安装',
  disabled: '已停用',
  enabled: '已启用',
  loading: '正在加载',
  preparing: '正在准备',
  ready: '就绪',
  active: '已激活',
  stopping: '正在停止',
  draining: '正在退出',
  unloaded: '已卸载',
  boot_resident: '开机常驻',
  disabled_next_boot: '重启后停用',
  failed: '失败',
  fail_stop: '异常停止',
  quarantined_next_boot: '重启后隔离',
  update_staged: '更新已暂存',
  reboot_required: '需要重启',
  remove_pending: '等待移除',
  unknown: '状态未知',
}

function note(label: string) {
  const item = new vscode.TreeItem(label)
  item.tooltip = label
  item.iconPath = new vscode.ThemeIcon('info')
  return item
}

// A collapsed group makes no requests. Missing companion support for one resource
// must not prevent the user from inspecting the other groups.
async function list(w: Workbench, group: Group, token: vscode.CancellationToken): Promise<vscode.TreeItem[]> {
  const { ref, kind } = group
  if (kind === 'quickapp') {
    const { apps, issues } = await w.client.call('device/inspect/apps', ref, token)
    const rows = apps.map(
      (app) =>
        new Resource(
          group,
          app.package,
          app.name || app.package,
          app.running ? 'runningApp' : 'app',
          app.running == null ? '状态未知' : app.running ? '运行中' : '已停止',
          {
            程序版本: app.program_version,
            登记版本: app.registered_version,
            进程号: app.pid,
            页面: app.pages.join(' → '),
          },
        ),
    )
    return [...rows, ...Object.values(issues).map((issue) => note(issue.message))]
  }
  if (kind === 'watchface') {
    const faces = await w.client.call('device/inspect/faces', ref, token)
    return faces.map(
      (face) =>
        new Resource(
          group,
          face.id,
          face.title || face.id,
          face.current ? 'currentFace' : 'face',
          face.current == null ? '状态未知' : face.current ? '当前表盘' : '',
          { 版本: face.version_code },
        ),
    )
  }
  const modules = await w.client.call('device/inspect/modules', ref, token)
  return modules.map(
    (item) =>
      new Resource(group, item.id, item.id, 'module', moduleState[item.state_name] ?? item.state_name, {
        版本: item.version,
        槽位: item.slot,
        待更新: item.update_pending ? '是' : '否',
      }),
  )
}

export function registerResources(w: Workbench, data: ReturnType<typeof registerFiles>, open: OpenPanel) {
  const changed = new vscode.EventEmitter<void>()
  let source: vscode.CancellationTokenSource | undefined
  let key: string | undefined
  const view = vscode.window.createTreeView<vscode.TreeItem>('velalab.resources', {
    treeDataProvider: {
      onDidChangeTreeData: changed.event,
      getTreeItem: (item) => item,
      async getChildren(group) {
        const ref = w.current?.ref
        if (!ref || !source) return []
        if (!group) return (Object.keys(kinds) as Kind[]).map((kind) => new Group(kind, ref))
        if (!(group instanceof Group) || group.ref.session !== ref.session) return []
        const token = source.token
        try {
          const rows = await list(w, group, token)
          if (token.isCancellationRequested) return []
          return rows.length ? rows : [note('暂无' + kinds[group.kind])]
        } catch (e) {
          return token.isCancellationRequested ? [] : [note(message(e))]
        }
      },
    },
  })

  function stop() {
    source?.cancel()
    source?.dispose()
    source = undefined
  }

  function refresh(force = false) {
    const current = w.current
    const state = current?.state
    let hint = w.error || state?.fault || undefined
    if (!hint) {
      if (!state) hint = w.device ? '正在连接设备…' : '请先选择设备'
      else if (state.official) hint = '请使用设备旁的「官方模拟器 · 快应用与调试」安装或启动应用。'
      else if (!state.running) hint = '设备已关机'
      else if (!current?.ref || !state.ready) hint = '正在等待设备启动…'
    }
    const ref = view.visible && !hint ? current?.ref : undefined
    const next = ref && [ref.id, ref.session, state?.generation, state?.bluetooth, state?.tools].join('/')
    if (view.message !== hint) view.message = hint
    if (!force && next === key) return
    key = next
    stop()
    if (ref) source = new vscode.CancellationTokenSource()
    changed.fire()
  }

  async function action(item: Resource | undefined, command: Action) {
    if (!(item instanceof Resource)) return
    const verb = actions[command]
    const { kind, ref } = item.group
    const current = w.current
    if (!current?.ref || current.ref.session !== ref.session)
      throw new Error('设备会话已变化，请重新选择资源。')
    const title = verb + '「' + item.title + '」'
    if (command === 'uninstallResource') {
      const choice = await vscode.window.showWarningMessage(
        '从「' + current.device.name + '」' + title + '？',
        { modal: true, detail: item.key },
        '卸载',
      )
      if (!choice || ref.session !== w.current?.ref?.session) return
    }
    const args = { ...ref, resource: item.key }
    try {
      const outcome = await progress(title, async () => {
        if (command === 'stopApp') {
          const result = await w.client.call('device/inspect/stop', args)
          return result === 'stopped' ? '已停止' : '应用未运行'
        }
        const result =
          command === 'uninstallResource'
            ? await w.client.call('device/inspect/uninstall', { ...args, kind })
            : await w.client.call('device/launch', { ...args, kind, restart: command === 'restartApp' })
        if (result.rebootRequired) return '设备已接收，需要重启'
        if (result.status === 'sent') return '启动请求已发送'
        return result.status === 'confirmed' ? '已' + verb : '设备已接收，尚未确认结果'
      })
      const line = current.device.name + ' · ' + item.title + ' · ' + outcome
      w.client.output.appendLine(line)
      vscode.window.setStatusBarMessage(line, 4500)
    } finally {
      if (w.current?.ref?.session === ref.session) refresh(true)
    }
  }

  for (const op of ['directories', 'export', 'import', 'clear', 'logs'] as const) {
    w.register('app.' + op, async (row?: Resource) => {
      if (!(row instanceof Resource) || row.group.kind !== 'quickapp') return
      const ref = row.group.ref
      if (op === 'logs') {
        const result = await w.client.call('device/inspect/apps', ref)
        if (ref.session !== w.current?.ref?.session) return
        const app = result.apps.find((a) => a.package === row.key)
        if (app?.running == null && Object.keys(result.issues).length)
          throw new Error(
            Object.values(result.issues)
              .map((issue) => issue.message)
              .join(' · '),
          )
        await open('logView', { source: 'quickapp', task: app?.pid, app: row.title })
      } else await data(ref, row.key, op)
    })
  }

  w.register('refreshResources', () => refresh(true))
  for (const command of Object.keys(actions) as Action[]) {
    w.register(command, (row?: Resource) => action(row, command))
  }
  w.context.subscriptions.push(
    view,
    changed,
    { dispose: stop },
    w.onChange(() => refresh()),
    view.onDidChangeVisibility(() => refresh()),
  )
  refresh()
}
