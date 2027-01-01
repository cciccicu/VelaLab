import { useLayoutEffect, useRef, useState, type PointerEvent, type ReactNode } from 'react'
import {
  Check,
  CircuitBoard,
  Columns2,
  Ellipsis,
  Folder,
  ListTree,
  Logs,
  Maximize,
  Minimize,
  Package,
  PanelBottom,
  PanelRight,
  Plus,
  Rows2,
  Smartphone,
  Stethoscope,
  TerminalSquare,
  Cable,
  Bug,
  ListOrdered,
  X,
} from 'lucide-react'
import { ActionMenu } from './ActionMenu'
import { modifier } from './platform'
import {
  closeTab,
  groups,
  ids,
  supportsTool,
  measure,
  moveTab,
  openTab,
  resize,
  toggleArea,
  type Divider,
  type Edge,
  type Layout,
  type Panel,
  type Rect,
  type Tab,
  type Target,
} from './dockLayout'

const tabs = {
  inspect: ['控件树', ListTree],
  logs: ['日志', Logs],
  resources: ['应用与资源', Package],
  nsh: ['NSH', TerminalSquare],
  files: ['文件', Folder],
  hardware: ['硬件模拟', CircuitBoard],
  phone: ['手机伴侣', Smartphone],
  diagnostics: ['设备诊断', Stethoscope],
  uart: ['UART', Cable],
  gdb: ['GDB', Bug],
  actions: ['连续操作', ListOrdered],
} as const
const barHeight = 39
type Controls = {
  official: boolean
  layout: Layout
  arrange: (layout: Layout) => void
  shortcuts: boolean
  connections: Partial<Record<Tab, boolean>>
}
const shortcut = (tab: Tab) => (ids.indexOf(tab) < 10 ? modifier + '+' + ((ids.indexOf(tab) + 1) % 10) : '')

export function ToolMenu({ layout, arrange, shortcuts, connections, panel, official }: Controls & { panel?: Panel }) {
  return (
    <ActionMenu title="打开调试工具" icon={<Plus />}>
      {ids.filter((id) => supportsTool(id, official)).map((id) => {
        const [label, Icon] = tabs[id]
        return (
          <button key={id} className="tool-choice" onClick={() => arrange(openTab(layout, id, panel))}>
            <Icon />
            {label}
            {connections[id] && <i className="lit" />}
            {panel?.group.active === id && <Check />}
            {shortcuts && <kbd className="menu-check">{shortcut(id)}</kbd>}
          </button>
        )
      })}
    </ActionMenu>
  )
}

type DragStart = (e: PointerEvent, tab: Tab) => void
function TabBar({ panel, controls, start }: { panel: Panel; controls: Controls; start: DragStart }) {
  const { layout, arrange, shortcuts, connections } = controls
  const { group, zone, rect } = panel
  const { active } = group
  const strip = useRef<HTMLDivElement>(null)
  const other = zone === 'right' ? 'bottom' : 'right'
  const maximize = () => arrange({ ...layout, focus: active, full: layout.full ? null : active })
  useLayoutEffect(() => {
    const row = strip.current!
    const tab = row.querySelector<HTMLElement>('[data-current=true]')!
    if (tab.offsetLeft < row.scrollLeft) row.scrollLeft = tab.offsetLeft
    else if (tab.offsetLeft + tab.offsetWidth > row.scrollLeft + row.clientWidth)
      row.scrollLeft = tab.offsetLeft + tab.offsetWidth - row.clientWidth
  }, [active, group.tabs, rect.width])

  return (
    <nav className="tabs" aria-label={tabs[active][0] + '工具组'} style={{ ...rect, height: barHeight }}>
      <div
        className="tab-strip"
        ref={strip}
        onWheel={(e) => {
          if (
            e.deltaY &&
            Math.abs(e.deltaY) > Math.abs(e.deltaX) &&
            e.currentTarget.scrollWidth > e.currentTarget.clientWidth
          ) {
            e.currentTarget.scrollLeft += e.deltaY
            e.stopPropagation()
          }
        }}
      >
        {group.tabs.map((id) => {
          const label = tabs[id][0]
          const hint = [label, shortcuts && shortcut(id), connections[id] && '已连接']
            .filter(Boolean)
            .join(' · ')
          return (
            <div
              key={id}
              data-tab={id}
              data-current={id === active}
              data-focus={id === layout.focus}
              onAuxClick={(e) => {
                if (e.button === 1) arrange(closeTab(layout, id))
              }}
            >
              <button
                className="tool-tab"
                aria-pressed={active === id}
                data-hint={hint}
                onPointerDown={(e) => start(e, id)}
                onClick={() => arrange(openTab(layout, id))}
                onDoubleClick={maximize}
              >
                {connections[id] && <i className="lit" />}
                {label}
              </button>
              <button
                className="icon close-tab"
                aria-label={(connections[id] ? '断开并关闭 ' : '关闭 ') + label}
                onClick={() => arrange(closeTab(layout, id))}
              >
                <X />
              </button>
            </div>
          )
        })}
      </div>
      <ToolMenu {...controls} panel={panel} />
      <div className="spacer" />
      <ActionMenu title="移动和拆分当前标签" icon={<Ellipsis />}>
        <button onClick={() => arrange(moveTab(layout, active, { zone: other }))}>
          {other === 'right' ? <PanelRight /> : <PanelBottom />}
          {other === 'right' ? '移到右侧栏' : '移到底栏'}
        </button>
        {group.tabs.length > 1 && (
          <>
            <button onClick={() => arrange(moveTab(layout, active, { zone, group, edge: 'bottom' }))}>
              <Rows2 />
              向下拆分
            </button>
            <button onClick={() => arrange(moveTab(layout, active, { zone, group, edge: 'right' }))}>
              <Columns2 />
              向右拆分
            </button>
          </>
        )}
        <button onClick={() => arrange(toggleArea({ ...layout, full: null }, zone))}>
          {zone === 'right' ? <PanelRight /> : <PanelBottom />}
          {zone === 'right' ? '收起右侧栏' : '收起底栏'}
        </button>
      </ActionMenu>
      <button className="icon" aria-label={layout.full ? '恢复布局' : '最大化工具组'} onClick={maximize}>
        {layout.full ? <Minimize /> : <Maximize />}
      </button>
    </nav>
  )
}

type Geometry = ReturnType<typeof measure>
type Drop = { target: Target; marker?: number }
function dropAt(view: Geometry, x: number, y: number, clientX: number, clientY: number): Drop | undefined {
  if (x < 0 || y < 0 || x >= view.width || y >= view.height) return
  const panel = view.panels.find(
    ({ rect: r }) => x >= r.left && y >= r.top && x < r.left + r.width && y < r.top + r.height,
  )
  if (!panel) {
    if (y >= view.stage.height - 70) return { target: { zone: 'bottom' } }
    if (x >= view.stage.width - 70) return { target: { zone: 'right' } }
    return
  }
  const { rect, group, zone } = panel
  if (y < rect.top + barHeight) {
    const tab = document.elementFromPoint(clientX, clientY)?.closest<HTMLElement>('[data-tab]')
    if (!tab) return { target: { zone, group } }
    const bounds = tab.getBoundingClientRect()
    const after = clientX > bounds.left + bounds.width / 2
    const index = group.tabs.indexOf(tab.dataset.tab as Tab) + Number(after)
    return {
      target: { zone, group, before: group.tabs[index] },
      marker: x - clientX + (after ? bounds.right : bounds.left),
    }
  }
  const u = (x - rect.left) / rect.width
  const v = (y - rect.top - barHeight) / (rect.height - barHeight)
  const nearest = Math.min(u, 1 - u, v, 1 - v)
  let edge: Edge | undefined
  if (nearest < 0.24)
    edge = nearest === u ? 'left' : nearest === 1 - u ? 'right' : nearest === v ? 'top' : 'bottom'
  return { target: { zone, group, edge } }
}

type Gesture = { x: number; y: number; pointer: number; layout: Layout } & (
  | { tab: Tab; moved?: boolean }
  | { divider: Divider }
)
type Preview = { layout: Layout; rect?: Rect; marker?: number; label?: string }

export function DockFrame({
  children,
  render,
  ...controls
}: Controls & {
  children: ReactNode
  render: (id: Tab, rect?: Rect) => ReactNode
}) {
  const { layout, arrange } = controls
  const canvas = useRef<HTMLDivElement>(null)
  const gesture = useRef<Gesture | null>(null)
  const [preview, setPreview] = useState<Preview>()
  const [dragging, setDragging] = useState(false)
  function endGesture() {
    gesture.current = null
    setDragging(false)
    setPreview(undefined)
  }
  const [size, setSize] = useState({ width: 0, height: 0 })
  useLayoutEffect(() => {
    // CSS sizes the canvas. Writing rounded measurements back to a scroll
    // container can toggle its scrollbars on every frame at fractional DPI.
    const host = canvas.current!
    const observer = new ResizeObserver(([{ contentRect: { width, height } }]) => {
      setSize({ width, height })
    })
    observer.observe(host)
    const cancel = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && gesture.current) endGesture()
    }
    window.addEventListener('keydown', cancel)
    return () => {
      observer.disconnect()
      window.removeEventListener('keydown', cancel)
    }
  }, [])

  const resizing = gesture.current && 'divider' in gesture.current
  const view = measure(resizing && preview ? preview.layout : layout, size.width, size.height)
  function start(e: PointerEvent, item: { tab: Tab } | { divider: Divider }) {
    if (e.button !== 0 || !e.isPrimary) return
    e.currentTarget.setPointerCapture(e.pointerId)
    gesture.current = { ...item, x: e.clientX, y: e.clientY, pointer: e.pointerId, layout }
  }
  function move(e: PointerEvent) {
    const drag = gesture.current
    if (!drag || drag.pointer !== e.pointerId) return
    const dx = e.clientX - drag.x
    const dy = e.clientY - drag.y
    if ('divider' in drag) {
      const delta = Math.round(drag.divider.axis === 'x' ? dx : dy)
      setPreview({ layout: resize(drag.layout, drag.divider, delta) })
      return
    }
    if (!drag.moved && Math.hypot(dx, dy) < 5) return
    if (!drag.moved) {
      // Transferring capture prevents a click on the old tab after a drag.
      canvas.current!.setPointerCapture(e.pointerId)
      drag.moved = true
      setDragging(true)
    }
    const bounds = canvas.current!.getBoundingClientRect()
    const drop = dropAt(view, e.clientX - bounds.left, e.clientY - bounds.top, e.clientX, e.clientY)
    if (!drop || (layout.full && drop.target.edge)) return setPreview(undefined)
    const next = moveTab(layout, drag.tab, drop.target)
    if (next === layout) return setPreview(undefined)
    next.full = layout.full ? drag.tab : null
    const future = measure(next, size.width, size.height)
    const rect = future.panels.find((p) => p.group.active === drag.tab)!.rect
    setPreview({ layout: next, rect, marker: drop.marker, label: tabs[drag.tab][0] })
  }

  // Hidden areas and inactive tabs keep their mounted pages.
  const open = [...groups(layout.right.root), ...groups(layout.bottom.root)].flatMap((group) => group.tabs)
  return (
    <div className="workbench">
      <div
        ref={canvas}
        className="dock-canvas"
        data-dragging={dragging}
        style={{ minWidth: view.minWidth, minHeight: view.minHeight }}
        onPointerMove={move}
        onPointerUp={(e) => {
          if (gesture.current?.pointer !== e.pointerId) return
          if (preview) arrange(preview.layout)
          endGesture()
        }}
        onPointerCancel={endGesture}
      >
        <div className="stage-slot" style={view.stage} hidden={!!layout.full}>
          {children}
        </div>
        {view.panels.map((panel, i) => (
          <TabBar key={i} panel={panel} controls={controls} start={(e, tab) => start(e, { tab })} />
        ))}
        {ids
          .filter((id) => open.includes(id))
          .map((id) => {
            const rect = view.panels.find((p) => p.group.active === id)?.rect
            return render(id, rect && { ...rect, top: rect.top + barHeight, height: rect.height - barHeight })
          })}
        {view.dividers.map((divider, i) => {
          const vertical = divider.axis === 'x'
          return (
            <div
              key={i}
              className="grip"
              role="separator"
              aria-label={vertical ? '调整宽度' : '调整高度'}
              aria-orientation={vertical ? 'vertical' : 'horizontal'}
              style={vertical ? { ...divider.rect, width: 7 } : { ...divider.rect, height: 7 }}
              onPointerDown={(e) => start(e, { divider })}
              onDoubleClick={() => arrange(resize(layout, divider))}
            />
          )
        })}
        {dragging && !layout.full && (
          <div className="dock-guides" style={view.stage}>
            <span>拖到右侧栏</span>
            <span>拖到底栏</span>
          </div>
        )}
        {preview?.rect && (
          <>
            <div className="dock-preview" style={preview.rect}>
              {preview.label}
            </div>
            {preview.marker !== undefined && (
              <div
                className="dock-marker"
                style={{ left: preview.marker, top: preview.rect.top, height: barHeight }}
              />
            )}
          </>
        )}
      </div>
    </div>
  )
}
