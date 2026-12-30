import { lazy, Suspense, useEffect, useState, type ReactNode } from 'react'
import {
  Check,
  ChevronsRight,
  Maximize,
  Minimize,
  PanelBottom,
  PanelRight,
  Pin,
  PinOff,
  Power,
  Sun,
  Link,
  Moon,
  LoaderCircle,
  MonitorOff,
  CircuitBoard,
  Folder,
  ListTree,
  Logs,
  Package,
  Smartphone,
  Stethoscope,
  TerminalSquare,
  X,
} from 'lucide-react'
import { ActionMenu } from './ActionMenu'
import { LogViewer } from './Logs'
import { Files } from './Files'
import { Resources } from './Resources'
import { Inspector } from './Inspector'
import { Phone } from './Phone'
import { Hardware } from './Hardware'
import { Diagnostics } from './Diagnostics'
import type { Controller } from './useDevice'
import type { Box, Point } from './api'
import './dock.css'

const Terminal = lazy(async () => ({ default: (await import('./Terminal')).Terminal }))
const tabs = {
  inspect: ['控件树', ListTree],
  logs: ['日志', Logs],
  resources: ['应用与资源', Package],
  terminal: ['终端', TerminalSquare],
  files: ['文件', Folder],
  hardware: ['硬件', CircuitBoard],
  phone: ['手机', Smartphone],
  diagnostics: ['诊断', Stethoscope],
} as const
export type Tab = keyof typeof tabs
export const ids = Object.keys(tabs) as Tab[]
export const defaultTools = ids.slice(0, 4)
export const defaultSize = { width: 460, height: 290 }
export type DockLayout = {
  position: 'right' | 'bottom'
  mode: 'open' | 'closed' | 'full'
  tab: Tab
  pinned: Tab[]
  width: number
  height: number
}

export type Destination =
  | { tab: 'diagnostics' | 'phone' }
  | { tab: 'hardware'; section: 'battery' | 'display' }

interface Props {
  destination?: Destination
  ctl: Controller
  layout: DockLayout
  arrange: (change: Partial<DockLayout>) => void
  onMark: (b: Box | null) => void
  pick: Point | null
  dark: boolean
  shortcuts: boolean
  raw: boolean
}

// Only block tools which need the missing capability. Host diagnostics, saved
// logs, power controls and the other terminal sessions remain accessible.
function unavailable(tab: Tab, ctl: Controller) {
  if (tab === 'diagnostics') return
  const { token, running, busy, status } = ctl
  if (tab === 'logs') {
    if (!status || busy) return { icon: LoaderCircle, label: '正在读取设备状态' }
    if (running || status.session) return
    return { icon: Logs, label: '设备尚未运行过', action: '开机', run: () => ctl.power('start') }
  }
  if (busy || !status) return { icon: LoaderCircle, label: busy === 'stop' ? '正在关机' : '正在连接设备' }
  if (!running) return { icon: Power, label: '设备已关机', action: '开机', run: () => ctl.power('start') }
  if (!token) return { icon: Link, label: '尚未连接设备', action: '连接', run: () => ctl.power('connect') }
  if (tab === 'terminal' && !status.debug)
    return { icon: TerminalSquare, label: '本次运行未启用调试端口', detail: '在此窗口重启设备即可启用' }
  if (tab === 'hardware' || tab === 'terminal') return
  if (status.boot?.state === 'starting') return { icon: LoaderCircle, label: '设备正在启动' }
  if (tab === 'files' && !status.tools)
    return { icon: Folder, label: '未启用设备端调试工具', detail: '关机后可在实例配置中启用' }
  if (tab === 'inspect') {
    if (status.boot?.state === 'failed' || status.fault)
      return { icon: MonitorOff, label: '当前无法查看控件', detail: '请在诊断中查看设备状态' }
    if (status.boot?.state !== 'ready' || !status.displayed || !status.panel)
      return { icon: MonitorOff, label: '当前无法查看控件', detail: '等待固件输出可用画面' }
    if (status.panel !== 'awake')
      return {
        icon: Moon,
        label: status.panel === 'off' ? '屏幕已熄灭' : '正在显示息屏表盘',
        action: '唤醒设备',
        run: () => ctl.operate('wake'),
      }
  }
}

function Page({
  active,
  state,
  children,
}: {
  active: boolean
  state: ReturnType<typeof unavailable>
  children: ReactNode
}) {
  const [visited, setVisited] = useState(false)
  useEffect(() => {
    if (active) setVisited(true)
  }, [active])
  return active || visited ? (
    <div hidden={!active} className="tool-page">
      <div className="tool-content" inert={!!state} aria-hidden={!!state}>
        <Suspense>{children}</Suspense>
      </div>
      {active && state && (
        <div className="tool-state" role="status">
          <state.icon size={24} strokeWidth={1.5} />
          <strong>{state.label}</strong>
          {state.detail && <span>{state.detail}</span>}
          {state.run && (
            <button className="outline" onClick={state.run}>
              {state.icon === Moon && <Sun />}
              {state.action}
            </button>
          )}
        </div>
      )}
    </div>
  ) : null
}

function ToolMenu({ layout, arrange, shortcuts }: Pick<Props, 'layout' | 'arrange' | 'shortcuts'>) {
  const { pinned, tab } = layout
  const visible = pinned.includes(tab) ? pinned : [...pinned, tab]
  return (
    <>
      {visible.map((id) => (
        <button
          key={id}
          className="tool-tab"
          aria-pressed={tab === id}
          data-hint={shortcuts ? tabs[id][0] + ' · Ctrl+' + (ids.indexOf(id) + 1) : undefined}
          onClick={() => arrange({ tab: id })}
        >
          {tabs[id][0]}
        </button>
      ))}
      <ActionMenu title="全部调试工具" icon={<ChevronsRight />}>
        {ids.map((id, i) => {
          const [label, Icon] = tabs[id]
          const fixed = pinned.includes(id)
          return (
            <div className="tool-choice" key={id}>
              <button onClick={() => arrange({ tab: id })}>
                <Icon />
                {label}
                {tab === id && <Check />}
                {shortcuts && <kbd className="menu-check">Ctrl+{i + 1}</kbd>}
              </button>
              <button
                className="icon"
                aria-label={(fixed ? '取消固定' : '固定') + label}
                aria-pressed={fixed}
                onClick={() => arrange({ pinned: fixed ? pinned.filter((t) => t !== id) : [id, ...pinned] })}
              >
                {fixed ? <PinOff /> : <Pin />}
              </button>
            </div>
          )
        })}
      </ActionMenu>
    </>
  )
}

export function Dock({ ctl, layout, arrange, pick, onMark, dark, raw, shortcuts, destination }: Props) {
  const { position, tab, mode } = layout
  const side = position === 'right'
  const full = mode === 'full'
  const active = mode === 'closed' ? null : tab
  const axis = side ? 'width' : 'height'
  const [drag, setDrag] = useState<number>()
  const { token, status, instance } = ctl
  const [logFilter, setLogFilter] = useState<{ task: string }>()
  const [folder, setFolder] = useState<{ path: string }>()
  const xring = !!ctl.model?.xring
  const ready = status?.boot?.state === 'ready'
  const tool = (id: Tab, enabled: boolean) => {
    const props = { token, active: enabled && active === id }
    switch (id) {
      case 'inspect':
        return <Inspector {...props} pick={pick} onMark={onMark} />
      case 'hardware':
        return (
          <Hardware
            {...props}
            jump={destination?.tab === 'hardware' ? destination : undefined}
            readings={ctl.readings}
            refreshHardware={ctl.refreshHardware}
            hardwareError={ctl.hardwareError}
            xring={xring}
            restarting={!!ctl.busy}
            restartAt={(level) => void ctl.power('restart', level)}
          />
        )
      case 'files':
        return <Files {...props} folder={folder} />
      case 'resources':
        return (
          <Resources
            {...props}
            openFiles={(path) => {
              setFolder({ path })
              arrange({ tab: 'files' })
            }}
            openLogs={(pid) => {
              setLogFilter({ task: pid == null ? '' : String(pid) })
              arrange({ tab: 'logs' })
            }}
          />
        )
      case 'phone':
        return (
          <Phone key={status?.generation} {...props} xring={xring} bluetooth={status?.bluetooth ?? null} />
        )
      case 'diagnostics':
        return (
          <Diagnostics
            {...props}
            raw={raw}
            instance={instance}
            status={status}
            overview={destination?.tab === 'diagnostics' ? destination : undefined}
          />
        )
      case 'logs':
        return (
          <LogViewer
            {...props}
            instance={instance}
            waiting={ctl.running && (!token || !status || status.boot?.state === 'starting')}
            disabled={!!token && status?.tools === false}
            filter={logFilter}
          />
        )
      case 'terminal':
        return <Terminal {...props} dark={dark} ready={ready} tools={!!status?.tools} />
    }
  }
  return (
    <section
      className="dock"
      aria-label="调试工具"
      hidden={!active}
      style={full ? undefined : { [axis]: drag ?? layout[axis] }}
    >
      {!full && (
        <div
          className="grip"
          role="separator"
          aria-label={side ? '调整调试工具宽度' : '调整调试工具高度'}
          aria-orientation={side ? 'vertical' : 'horizontal'}
          title="拖动调整大小，双击恢复默认"
          onPointerDown={(e) => {
            if (e.button === 0) e.currentTarget.setPointerCapture(e.pointerId)
          }}
          onPointerMove={(e) => {
            if (!e.currentTarget.hasPointerCapture(e.pointerId)) return
            const bounds = e.currentTarget.parentElement!.getBoundingClientRect()
            setDrag(side ? bounds.right - e.clientX : bounds.bottom - e.clientY)
          }}
          onLostPointerCapture={(e) => {
            if (drag === undefined) return
            const bounds = e.currentTarget.parentElement!.getBoundingClientRect()
            arrange({ [axis]: Math.round(bounds[axis]) })
            setDrag(undefined)
          }}
          onDoubleClick={() => arrange({ [axis]: defaultSize[axis] })}
        />
      )}
      <nav className="tabs" aria-label="调试工具切换">
        <ToolMenu layout={layout} arrange={arrange} shortcuts={shortcuts} />
        <div className="spacer" />
        <button
          className="icon"
          aria-label={side ? '停靠到底部' : '停靠到右侧'}
          onClick={() => arrange({ position: side ? 'bottom' : 'right', mode: 'open' })}
        >
          {side ? <PanelBottom /> : <PanelRight />}
        </button>
        <button
          className="icon"
          aria-label={full ? '恢复布局' : '最大化调试工具'}
          onClick={() => arrange({ mode: full ? 'open' : 'full' })}
        >
          {full ? <Minimize /> : <Maximize />}
        </button>
        <button className="icon" aria-label="收起调试工具" onClick={() => arrange({ mode: 'closed' })}>
          <X />
        </button>
      </nav>
      <div className="tool-area">
        {ids.map((id) => {
          const state = unavailable(id, ctl)
          return (
            <Page key={id} active={id === active} state={state}>
              {(id === 'diagnostics' || (id === 'logs' ? !state : !!token)) && tool(id, !state)}
            </Page>
          )
        })}
      </div>
    </section>
  )
}
