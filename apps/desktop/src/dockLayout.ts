export const ids = [
  'inspect',
  'logs',
  'resources',
  'nsh',
  'files',
  'hardware',
  'phone',
  'diagnostics',
  'uart',
  'gdb',
  'actions',
] as const
export type Tab = (typeof ids)[number]
const officialTools: Tab[] = ['inspect', 'logs', 'resources', 'nsh', 'diagnostics']
export function supportsTool(tab: Tab, official: boolean) {
  return !official || officialTools.includes(tab)
}
export type Zone = 'right' | 'bottom'
export type Edge = Zone | 'left' | 'top'
type Axis = 'x' | 'y'
export type Group = { tabs: Tab[]; active: Tab }
type Split = { axis: Axis; ratio: number; first: Pane; second: Pane }
type Pane = Group | Split
type Area = { root: Pane | null; hidden: boolean; size: number }
export type Layout = {
  right: Area
  bottom: Area
  sidebar: boolean
  focus: Tab
  full: Tab | null
}

const zones = ['right', 'bottom'] as const
const sizes = { right: 460, bottom: 252 }
export function defaultLayout(previous?: Layout): Layout {
  // Resetting the layout should never disconnect an open terminal.
  const sessions = (['uart', 'gdb'] as const).filter((id) => previous && findGroup(previous, id))
  return {
    sidebar: true,
    right: { size: sizes.right, hidden: false, root: { tabs: ['inspect', 'resources'], active: 'inspect' } },
    bottom: {
      size: sizes.bottom,
      hidden: false,
      root: { tabs: ['logs', 'nsh', ...sessions], active: 'logs' },
    },
    focus: 'inspect',
    full: null,
  }
}

export function groups(node: Pane | null): Group[] {
  if (!node) return []
  return 'tabs' in node ? [node] : [...groups(node.first), ...groups(node.second)]
}

export function findGroup(layout: Layout, tab: Tab) {
  for (const zone of zones) {
    const group = groups(layout[zone].root).find((g) => g.tabs.includes(tab))
    if (group) return { zone, group }
  }
}

export function visible(layout: Layout, tab: Tab) {
  if (layout.full) return layout.full === tab
  const location = findGroup(layout, tab)
  return !!location && !layout[location.zone].hidden && location.group.active === tab
}

// Edits use the original nodes as anchors. Removing the last tab in a group
// promotes its sibling without invalidating the drop target in that sibling.
function rewrite(node: Pane | null, edit: (group: Group) => Pane | null): Pane | null {
  if (!node || 'tabs' in node) return node && edit(node)
  const first = rewrite(node.first, edit)
  const second = rewrite(node.second, edit)
  if (!first || !second) return first || second
  return { ...node, first, second }
}

function remove(group: Group, tab: Tab): Group | null {
  const i = group.tabs.indexOf(tab)
  if (i < 0) return group
  const tabs = group.tabs.filter((t) => t !== tab)
  if (!tabs.length) return null
  return { tabs, active: tab === group.active ? (tabs[i] ?? tabs[i - 1]) : group.active }
}

export function closeTab(layout: Layout, tab: Tab): Layout {
  const { zone, group } = findGroup(layout, tab)!
  const rest = remove(group, tab)
  const root = rewrite(layout[zone].root, (g) => (g === group ? rest : g))
  const next = rest?.active
  const full = layout.full === tab ? (next ?? null) : layout.full
  return refocus({ ...layout, [zone]: { ...layout[zone], root }, full }, next)
}

function refocus(layout: Layout, next?: Tab): Layout {
  if (visible(layout, layout.focus)) return layout
  return { ...layout, focus: next ?? ids.find((id) => visible(layout, id)) ?? 'inspect' }
}

export type Target = { zone: Zone; group?: Group; edge?: Edge; before?: Tab }
export function moveTab(layout: Layout, tab: Tab, target: Target): Layout {
  const { zone, edge, before } = target
  const dest = target.group ?? groups(layout[zone].root)[0]
  if (edge && dest?.tabs.length === 1 && dest.active === tab) return layout
  const single: Group = { tabs: [tab], active: tab }
  function edit(group: Group): Pane | null {
    const rest = remove(group, tab)
    if (group !== dest) return rest
    if (!rest) return single
    if (edge) {
      const start = edge === 'left' || edge === 'top'
      return {
        axis: edge === 'left' || edge === 'right' ? 'x' : 'y',
        ratio: 0.5,
        first: start ? single : rest,
        second: start ? rest : single,
      }
    }
    if (before === tab) return { ...group, active: tab }
    const tabs = rest.tabs.slice()
    tabs.splice(before ? tabs.indexOf(before) : tabs.length, 0, tab)
    return { tabs, active: tab }
  }
  const result = { ...layout, focus: tab, full: null }
  for (const key of zones) {
    const area = layout[key]
    const root = rewrite(area.root, edit)
    result[key] = key === zone ? { ...area, root: root ?? single, hidden: false } : { ...area, root }
  }
  return result
}

export function openTab(layout: Layout, tab: Tab, from?: Target): Layout {
  const current = findGroup(layout, tab)
  if (current) {
    const { zone, group } = current
    const area = layout[zone]
    const root = rewrite(area.root, (g) => (g === group ? { ...g, active: tab } : g))
    const full = layout.full && group.tabs.includes(layout.full) ? tab : null
    return { ...layout, [zone]: { ...area, hidden: false, root }, full, focus: tab }
  }
  const preferred = ['logs', 'nsh', 'uart', 'gdb'].includes(tab) ? 'bottom' : 'right'
  const next = moveTab(layout, tab, from ?? { zone: preferred })
  if (layout.full && from?.group?.tabs.includes(layout.full)) next.full = tab
  return next
}

export function toggleArea(layout: Layout, zone: Zone): Layout {
  const area = layout[zone]
  if (!area.root) return moveTab(layout, zone === 'right' ? 'inspect' : 'logs', { zone })
  const hidden = !area.hidden && !layout.full
  return refocus({ ...layout, full: null, [zone]: { ...area, hidden } })
}

export type Rect = { left: number; top: number; width: number; height: number }
export type Panel = { group: Group; zone: Zone; rect: Rect }
export type Divider = { axis: Axis; zone: Zone; split?: Split; rect: Rect; min: number; max: number }
const clamp = (n: number, min: number, max: number) => Math.max(min, Math.min(max, n))

function minimum(pane: Pane, axis: Axis): number {
  if ('tabs' in pane) return axis === 'x' ? 280 : pane.tabs.includes('logs') ? 210 : 170
  const a = minimum(pane.first, axis)
  const b = minimum(pane.second, axis)
  return axis === pane.axis ? a + b : Math.max(a, b)
}

// Keep every tool in a stable DOM slot, even when a split is added or removed.
export function measure(layout: Layout, width: number, height: number) {
  const panels: Panel[] = []
  const dividers: Divider[] = []
  const stage = { left: 0, top: 0, width, height }
  if (layout.full) {
    panels.push({ ...findGroup(layout, layout.full)!, rect: stage })
    return { stage, panels, dividers, width, height, minWidth: 0, minHeight: 0 }
  }
  function divide(zone: Zone, node: Pane, rect: Rect) {
    if ('tabs' in node) {
      panels.push({ group: node, zone, rect })
      return
    }
    const { axis, first, second } = node
    const horizontal = axis === 'x'
    const dim = horizontal ? 'width' : 'height'
    const pos = horizontal ? 'left' : 'top'
    const min = minimum(first, axis)
    const max = rect[dim] - minimum(second, axis)
    const n = clamp(Math.round(rect[dim] * node.ratio), min, max)
    dividers.push({ axis, zone, split: node, rect: { ...rect, [pos]: rect[pos] + n }, min, max })
    divide(zone, first, { ...rect, [dim]: n })
    divide(zone, second, { ...rect, [pos]: rect[pos] + n, [dim]: rect[dim] - n })
  }
  const right = !layout.right.hidden && layout.right.root
  const bottom = !layout.bottom.hidden && layout.bottom.root
  const minTop = Math.max(270, right ? minimum(right, 'y') : 0)
  const minSide = right ? minimum(right, 'x') : 0
  const minBottom = bottom ? minimum(bottom, 'y') : 0
  const minWidth = Math.max(310 + minSide, bottom ? minimum(bottom, 'x') : 0)
  const minHeight = minTop + minBottom
  width = Math.max(width, minWidth)
  height = Math.max(height, minHeight)
  stage.width = width
  stage.height = height
  if (bottom) {
    const max = height - minTop
    const h = clamp(layout.bottom.size, minBottom, max)
    stage.height -= h
    const rect = { left: 0, top: stage.height, width, height: h }
    dividers.push({ axis: 'y', zone: 'bottom', rect, min: minBottom, max })
    divide('bottom', bottom, rect)
  }
  if (right) {
    const max = width - 310
    const w = clamp(layout.right.size, minSide, max)
    stage.width -= w
    const rect = { left: stage.width, top: 0, width: w, height: stage.height }
    dividers.push({ axis: 'x', zone: 'right', rect, min: minSide, max })
    divide('right', right, rect)
  }
  return { stage, panels, dividers, width, height, minWidth, minHeight }
}

export function resize(layout: Layout, divider: Divider, delta?: number): Layout {
  const { zone, axis, min, max, rect, split } = divider
  const area = layout[zone]
  const length = axis === 'x' ? rect.width : rect.height
  if (!split) {
    const size = delta === undefined ? sizes[zone] : clamp(length - delta, min, max)
    return { ...layout, [zone]: { ...area, size } }
  }
  const current = clamp(Math.round(length * split.ratio), min, max)
  const ratio = delta === undefined ? 0.5 : clamp(current + delta, min, max) / length
  function update(node: Pane): Pane {
    if (node === split) return { ...split, ratio }
    if ('tabs' in node) return node
    return { ...node, first: update(node.first), second: update(node.second) }
  }
  return { ...layout, [zone]: { ...area, root: update(area.root!) } }
}
