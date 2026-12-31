import * as vscode from 'vscode'
import type { Session } from './api'
import { message } from './client'
import type { Bounds, Workbench } from './workbench'

type Widget = {
  id: number
  parent: number | null
  kind: string
  text: string | null
  bounds: Bounds
  unclipped_bounds: Bounds | null
  properties: string[]
  visible: boolean | null
}
type Page = { revision: string; layer: 'active' | 'top' | 'system'; nodes: Widget[] }

export type InspectorMethods = {
  'device/inspect/widgets': [Session & { after?: string; text?: string }, Page]
}

const layers = { active: '当前页面', top: '顶层', system: '系统层' }
const flags: Record<string, string> = {
  clickable: '可点击',
  click_focusable: '点击聚焦',
  checkable: '可勾选',
  scrollable: '可滚动',
  press_lock: '按压锁定',
  event_bubble: '事件冒泡',
  gesture_bubble: '手势冒泡',
  advanced_hit_test: '自定义命中',
  floating: '浮动',
  overflow_visible: '允许溢出',
  checked: '已勾选',
  focused: '已聚焦',
  focus_key: '按键聚焦',
  edited: '编辑中',
  hovered: '悬停',
  pressed: '按下',
  scrolled: '滚动中',
  disabled: '已禁用',
}
const kinds: Record<string, string> = {
  object: '对象',
  other: '控件',
  label: '文字',
  span: '文本段',
  image: '图片',
  img: '图片',
  btn: '按钮',
  button: '按钮',
}

class Row extends vscode.TreeItem {
  children: Row[] = []
  readonly depth: number
  constructor(
    label: string,
    readonly parent?: Row,
    readonly widget?: Widget,
  ) {
    super(label)
    this.depth = parent ? parent.depth + 1 : 0
  }
}

function attributes(row: Row) {
  const node = row.widget!
  const [l, t, r, b] = node.bounds
  const fields = new Row('属性', row)
  fields.id = row.id + '/properties'
  fields.iconPath = new vscode.ThemeIcon('settings')
  fields.collapsibleState = vscode.TreeItemCollapsibleState.Collapsed
  function add(label: string, value: string) {
    const field = new Row(label, fields)
    field.id = fields.id + '/' + label
    field.description = value
    field.tooltip = value
    fields.children.push(field)
  }
  add('类型', node.kind)
  if (node.text != null) add('文字', node.text)
  add('边界', node.bounds.join(', '))
  add('中心', `${Math.floor((l + r) / 2)}, ${Math.floor((t + b) / 2)}`)
  if (node.unclipped_bounds) add('裁剪前', node.unclipped_bounds.join(', '))
  if (node.visible != null) add('可见', node.visible ? '是' : '否')
  if (node.properties.length) add('特性', node.properties.map((key) => flags[key] ?? key).join('、'))
  return fields
}

function index(page: Page) {
  const roots: Row[] = []
  const byId = new Map<number, Row>()
  const byPath = new Map<string, Row>()
  for (const node of page.nodes) {
    const parent = node.parent == null ? undefined : byId.get(node.parent)
    const siblings = parent?.children ?? roots
    const kind = kinds[node.kind] ?? node.kind
    const row = new Row(node.text || kind, parent, node)
    // Runtime IDs only belong to this observation. Expansion follows position and type.
    row.id = `${parent?.id ?? page.layer}/${siblings.length}:${node.kind}`
    row.contextValue = 'widget'
    row.collapsibleState = parent
      ? vscode.TreeItemCollapsibleState.Collapsed
      : vscode.TreeItemCollapsibleState.Expanded
    const [l, t, r, b] = node.bounds
    row.description = `${node.text ? kind + ' · ' : ''}${r - l + 1} × ${b - t + 1}`
    row.tooltip = [
      `#${node.id} · ${node.kind}`,
      node.text,
      `边界  ${node.bounds.join(', ')}`,
      node.properties.map((key) => flags[key] ?? key).join('、'),
    ]
      .filter(Boolean)
      .join('\n')
    row.iconPath = new vscode.ThemeIcon(
      node.text ? 'symbol-string' : ['image', 'img'].includes(node.kind) ? 'file-media' : 'symbol-object',
    )
    siblings.push(row)
    byId.set(node.id, row)
    byPath.set(row.id, row)
  }
  return { roots, byPath, revision: page.revision, layer: layers[page.layer] }
}

function components(nodes: import('./official').Component[]): ReturnType<typeof index> {
  const roots: Row[] = []
  const byId = new Map<number, Row>()
  const byPath = new Map<string, Row>()
  for (const node of nodes) {
    const parent = node.parent == null ? undefined : byId.get(node.parent)
    const row = new Row(node.name, parent)
    row.id = 'component-' + node.id
    row.description = node.value || '#' + node.id
    row.tooltip = node.attributes.map(([k, v]) => k + ' = ' + v).join('\n')
    for (const [k, v] of node.attributes) {
      const attr = new Row(k, row)
      attr.description = v
      row.children.push(attr)
    }
    if (parent) parent.children.push(row)
    else roots.push(row)
    byPath.set(row.id, row)
    byId.set(node.id, row)
  }
  for (const row of byId.values()) {
    if (row.children.length) row.collapsibleState = row.parent ? vscode.TreeItemCollapsibleState.Collapsed : vscode.TreeItemCollapsibleState.Expanded
  }
  return { roots, byPath, revision: '', layer: '快应用组件' }
}

export function registerInspector(w: Workbench) {
  let tree: ReturnType<typeof index> | undefined
  const changed = new vscode.EventEmitter<void>()
  const view = vscode.window.createTreeView<Row>('velalab.inspector', {
    showCollapseAll: true,
    treeDataProvider: {
      onDidChangeTreeData: changed.event,
      getTreeItem: (row) => row,
      getParent: (row) => row.parent,
      getChildren: (row) => {
        if (!row) return tree?.roots ?? []
        return row.widget ? [...row.children, attributes(row)] : row.children
      },
    },
  })
  let active: vscode.CancellationTokenSource | undefined
  let session: string | undefined
  let generation: number | null | undefined
  let selected: string | undefined
  let paused = false
  let waiting: vscode.CancellationTokenSource | undefined
  let pendingPick: [number, number] | undefined

  function highlight() {
    const widget = selected ? tree?.byPath.get(selected)?.widget : undefined
    w.highlight(view.visible && widget?.visible !== false ? widget?.bounds : undefined)
  }

  function stop() {
    active?.cancel()
    active?.dispose()
    active = undefined
  }

  async function reveal([x, y]: [number, number]) {
    let best: Row | undefined
    for (const row of tree?.byPath.values() ?? []) {
      if (!row.widget) continue
      const {
        bounds: [l, t, r, b],
        visible,
      } = row.widget!
      if (visible !== false && l <= x && x <= r && t <= y && y <= b && (!best || row.depth >= best.depth))
        best = row
    }
    if (!best) {
      vscode.window.setStatusBarMessage('该位置没有可见控件', 2200)
      return
    }
    await view.reveal(best, { select: true, focus: true })
  }

  async function observe(ref: Session, token: vscode.CancellationToken) {
    if (w.current?.state.official) {
      while (!token.isCancellationRequested) {
        const result = await w.client.call('device/officialAction', { ...ref, action: 'tree' }, token)
        if (token.isCancellationRequested) return
        tree = components(result as import('./official').Component[])
        view.description = tree.layer
        view.message = tree.roots.length ? undefined : '当前页面没有可见组件'
        changed.fire()
        if (paused) return
        await new Promise(resolve => setTimeout(resolve, 1000))
      }
      return
    }
    do {
      const page = await w.client.call('device/inspect/widgets', { ...ref, after: tree?.revision }, token)
      if (token.isCancellationRequested) return
      tree = index(page)
      if (selected && !tree.byPath.has(selected)) selected = undefined
      view.description = tree.layer + (paused ? ' · 已暂停' : '')
      view.message = tree.roots.length ? undefined : '当前页面没有可见控件'
      changed.fire()
      highlight()
      if (pendingPick) {
        const point = pendingPick
        pendingPick = undefined
        await reveal(point)
      }
    } while (!paused && !token.isCancellationRequested)
  }

  function sync(force = false) {
    const current = w.current
    const state = current?.state
    let hint = w.error || state?.fault || undefined
    if (!hint) {
      if (!state) hint = w.device ? '正在连接设备…' : '请先选择设备'
      else if (!state.running) hint = '设备已关机'
      else if (!current?.ref || !state.ready) hint = '正在等待设备启动…'
      else if (state.official && !state.inspecting) hint = '在设备列表的「官方模拟器 · 快应用与调试」中启动调试后，可查看组件树。'
      else if (state.official && state.paused) hint = '设备已暂停'
      else if (!state.screen) hint = '正在等待屏幕状态…'
      else if (state.screen !== 'awake') hint = '屏幕未点亮，唤醒后可查看控件'
    }
    const ref = hint ? undefined : current?.ref
    const switched = session !== ref?.session || generation !== state?.generation
    if (switched || force || !view.visible) {
      stop()
      waiting?.cancel()
    }
    if (switched) {
      session = ref?.session
      generation = state?.generation
      tree = undefined
      pendingPick = undefined
      selected = undefined
      view.description = undefined
      changed.fire()
      highlight()
    }
    if (!view.visible || !ref) {
      if (view.message !== hint) view.message = hint
      return
    }
    if (active || waiting) return
    if (paused && !force) {
      if (!tree) view.message = '已暂停，刷新可读取当前页面'
      return
    }
    if (force) {
      tree = undefined
      changed.fire()
      highlight()
    }
    if (!tree) view.message = '正在读取控件树…'
    const source = new vscode.CancellationTokenSource()
    active = source
    void observe(ref, source.token).catch((error) => {
      if (active !== source) return
      tree = undefined
      view.description = undefined
      changed.fire()
      highlight()
      view.message = message(error)
      w.client.output.appendLine('读取控件树失败 · ' + view.message)
    })
  }

  function pause(value: boolean) {
    paused = value
    void vscode.commands.executeCommand('setContext', 'velalab.inspectorPaused', paused)
    view.description = [tree?.layer, paused && '已暂停'].filter(Boolean).join(' · ')
    stop()
    sync()
  }

  w.register('findWidget', async () => {
    const rows = tree?.byPath
    if (!rows?.size) return
    const selected = await vscode.window.showQuickPick(
      [...rows.values()].map((row) => {
        if (!row.widget) return { label: String(row.label), description: String(row.description), detail: String(row.tooltip), row }
        const node = row.widget!
        return {
          label: node.text || kinds[node.kind] || node.kind,
          description: '#' + node.id + ' · ' + node.kind,
          detail: node.bounds.join(', ') + '  ' + node.properties.map((k) => flags[k] ?? k).join(' '),
          row,
        }
      }),
      {
        title: '查找控件',
        placeHolder: '文字、编号、类型、坐标或特性',
        matchOnDescription: true,
        matchOnDetail: true,
      },
    )
    if (!selected) return
    const next = tree?.byPath.get(selected.row.id!)
    if (next) await view.reveal(next, { select: true, focus: true })
    else vscode.window.setStatusBarMessage('该控件已不在当前页面', 2500)
  })
  w.register('waitWidget', async () => {
    if (w.current?.state.official) return vscode.window.showInformationMessage('等待原生控件仅适用于真机固件模拟器。')
    const ref = w.current?.ref
    if (!ref || !tree || waiting) return
    const text = await vscode.window.showInputBox({
      title: '等待控件或页面变化',
      prompt: '输入要等待的文字，留空等待当前页面发生变化',
    })
    if (text === undefined || waiting || !tree || ref.session !== w.current?.ref?.session) return
    const after = text ? undefined : tree.revision
    const source = (waiting = new vscode.CancellationTokenSource())
    stop()
    try {
      const page = await vscode.window.withProgress(
        {
          title: text ? '等待控件 · ' + text : '等待页面变化',
          location: vscode.ProgressLocation.Notification,
          cancellable: true,
        },
        async (_, token) => {
          const listener = token.onCancellationRequested(() => source.cancel())
          try {
            return await w.client.call(
              'device/inspect/widgets',
              { ...ref, text: text || undefined, after },
              source.token,
            )
          } finally {
            listener.dispose()
          }
        },
      )
      if (source.token.isCancellationRequested) return
      tree = index(page)
      changed.fire()
      const match = text && [...tree.byPath.values()].find((row) => row.widget?.text?.includes(text))
      if (match) await view.reveal(match, { select: true, focus: true })
      vscode.window.setStatusBarMessage(text ? '已找到文字 · ' + text : '页面已更新', 3000)
    } finally {
      waiting = undefined
      source.dispose()
      sync()
    }
  })
  w.register('pauseInspector', () => pause(true))
  w.register('resumeInspector', () => pause(false))
  w.register('refreshInspector', () => sync(true))
  w.register('copyWidget', (row?: Row) => {
    if (row?.widget) return vscode.env.clipboard.writeText(JSON.stringify(row.widget, null, 2))
  })
  w.register('pickWidgetAt', async (point?: [number, number]) => {
    const ref = w.current?.ref
    if (!ref || !point) return
    if (!view.visible) await vscode.commands.executeCommand('velalab.inspector.focus')
    if (ref.session !== w.current?.ref?.session) return
    if (tree) await reveal(point)
    else if (session === ref.session) {
      pendingPick = point
      if (!active) sync(true)
    }
  })
  w.context.subscriptions.push(
    view,
    changed,
    {
      dispose() {
        stop()
        waiting?.cancel()
      },
    },
    w.onChange(() => sync()),
    view.onDidChangeVisibility(({ visible }) => {
      sync(visible && !paused)
      highlight()
    }),
    view.onDidChangeSelection(({ selection }) => {
      let row: Row | undefined = selection[0]
      while (row && !row.widget) row = row.parent
      selected = row?.id
      highlight()
    }),
  )
  sync()
}
