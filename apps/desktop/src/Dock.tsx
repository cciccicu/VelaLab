import { lazy, Suspense, useEffect, useState, type ReactNode } from 'react'
import { Power, Sun, Link, Moon, LoaderCircle, MonitorOff, Folder, Logs, TerminalSquare } from 'lucide-react'
import { DockFrame } from './DockFrame'
import { openTab, type Layout, type Tab, type Rect } from './dockLayout'
import { Actions } from './Actions'
import { LogViewer, type LogFilter } from './Logs'
import { Files } from './Files'
import { Resources } from './Resources'
import type { Installer } from './Installer'
import { OfficialTools } from './OfficialTools'
import { Inspector } from './Inspector'
import { Phone } from './Phone'
import { Hardware } from './Hardware'
import { Diagnostics } from './Diagnostics'
import type { Controller } from './useDevice'
import type { Box, Point } from './api'
import './dock.css'

const Terminal = lazy(async () => ({ default: (await import('./Terminal')).Terminal }))
export type Destination =
  | { tab: 'diagnostics' | 'phone' }
  | { tab: 'hardware'; section: 'battery' | 'display' }

interface Props {
  installer: Installer
  destination?: Destination
  ctl: Controller
  children: ReactNode
  layout: Layout
  arrange: (change: Partial<Layout>) => void
  connections: Partial<Record<Tab, boolean>>
  onConnection: (id: Tab, connected: boolean) => void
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
  const { token, running, busy, binding, status } = ctl
  if (ctl.current?.official) {
    if (tab !== 'logs' && status?.fault) return { icon: MonitorOff, label: '官方模拟器不可用', detail: status.fault }
    if (tab !== 'logs' && status?.boot?.state === 'starting')
      return { icon: LoaderCircle, spin: true, label: '官方模拟器正在启动' }
    if (running && token && (tab === 'logs' || (status?.boot?.state === 'ready' && !status.paused))) return
    if (tab === 'logs' && !running && !busy)
      return { icon: Power, label: '开机后可查看实时日志', action: '开机', run: () => ctl.power('start') }
  }
  if (tab === 'logs') {
    if (busy === 'start' || busy === 'restart' || running) return
    if (!status || busy) return { icon: LoaderCircle, spin: true, label: '正在读取设备状态' }
    if (running || status.session) return
    return { icon: Logs, label: '设备尚未运行过', action: '开机', run: () => ctl.power('start') }
  }
  if (busy || binding || !status)
    return { icon: LoaderCircle, spin: true, label: busy === 'stop' ? '正在关机' : busy === 'start' ? '正在开机' : '正在连接设备' }
  if (!running && tab === 'files') return
  if (status.paused && tab !== 'gdb' && tab !== 'uart')
    return { icon: Power, label: '设备已暂停', action: '继续运行', run: () => ctl.operate('resume') }
  if (!running) return { icon: Power, label: '设备已关机', action: '开机', run: () => ctl.power('start') }
  if (!token) return { icon: Link, label: '尚未连接设备', action: '连接', run: () => ctl.power('connect') }
  if (tab === 'nsh' && !status.tools)
    return { icon: TerminalSquare, label: '未启用设备端调试工具', detail: '关机后可在实例配置中启用' }
  const terminal = tab === 'nsh' || tab === 'uart' || tab === 'gdb'
  if (terminal && !status.debug)
    return { icon: TerminalSquare, label: '本次运行未启用调试端口', detail: '在此窗口重启设备即可启用' }
  if (tab === 'hardware' || terminal) return
  if (status.boot?.state === 'starting') return { icon: LoaderCircle, spin: true, label: '设备正在启动' }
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
  id,
  rect,
  focus,
  state,
  children,
}: {
  id: Tab
  rect?: Rect
  focus: () => void
  state: ReturnType<typeof unavailable>
  children: ReactNode
}) {
  const active = !!rect
  const [visited, setVisited] = useState(false)
  useEffect(() => {
    if (active) setVisited(true)
  }, [active])
  return active || visited ? (
    <div
      hidden={!active}
      className="tool-page"
      data-tool={id}
      style={rect}
      onPointerDownCapture={focus}
      onFocusCapture={focus}
    >
      <div className="tool-content" inert={!!state} aria-hidden={!!state}>
        <Suspense>{children}</Suspense>
      </div>
      {active && state && (
        <div className="tool-state" role="status">
          <state.icon size={24} strokeWidth={1.5} className={'spin' in state && state.spin ? 'spin' : undefined} />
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

export function Dock({
  installer,
  ctl,
  layout,
  arrange,
  pick,
  onMark,
  dark,
  raw,
  shortcuts,
  destination,
  children,
  connections,
  onConnection,
}: Props) {
  const { token, status, instance } = ctl
  const [logFilter, setLogFilter] = useState<(LogFilter & { generation?: number })>()
  function openLogs(source: LogFilter['source'], pid?: number | null) {
    setLogFilter({ source, task: pid == null ? '' : String(pid), generation: status?.generation })
    arrange(openTab(layout, 'logs'))
  }
  const [folder, setFolder] = useState<{ path: string }>()
  const xring = !!ctl.model?.xring
  const ready = status?.boot?.state === 'ready'
  const tool = (id: Tab, enabled: boolean) => {
    const props = { token, active: enabled }
    if (ctl.current?.official && id !== 'logs' && id !== 'nsh')
      return ['diagnostics', 'resources', 'inspect'].includes(id)
        ? <OfficialTools installer={installer} key={token + id} ctl={ctl} tab={id} active={enabled} />
        : null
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
        return ctl.running
          ? <Files key={token} {...props} folder={folder} />
          : <Files key={'data-' + instance} {...props} offline={instance} />
      case 'resources':
        return (
          <Resources
            key={installer.receipt?.revision}
            installer={installer}
            {...props}
            openFiles={(path) => {
              setFolder({ path })
              arrange(openTab(layout, 'files'))
            }}
            openLogs={(pid) => openLogs('quickapp', pid)}
          />
        )
      case 'phone':
        return (
          <Phone key={status?.generation ?? 0} {...props} xring={xring} bluetooth={status?.bluetooth ?? null} />
        )
      case 'diagnostics':
        return (
          <Diagnostics
            {...props}
            raw={raw}
            instance={instance}
            status={status}
            openTaskLogs={(pid) => openLogs('system', pid)}
            overview={destination?.tab === 'diagnostics' ? destination : undefined}
          />
        )
      case 'logs':
        return (
          <LogViewer
            key={instance}
            {...props}
            instance={instance}
            waiting={!!ctl.busy || (ctl.running && (!token || !status || status.boot?.state === 'starting'))}
            disabled={!!token && status?.tools === false}
            paused={!!status?.paused}
            filter={logFilter?.generation === status?.generation ? logFilter : undefined}
          />
        )
      case 'actions':
        return <Actions key={token} token={token} instance={instance} raw={raw} model={ctl.model!} />
      case 'nsh':
      case 'uart':
      case 'gdb':
        return (
          <Terminal
            key={token}
            {...props}
            kind={id}
            instance={instance}
            dark={dark}
            ready={ready}
            tools={!!ctl.current?.official || !!status?.tools}
            focused={layout.focus === id}
            onConnection={onConnection}
          />
        )
    }
  }
  return (
    <DockFrame
      official={!!ctl.current?.official}
      layout={layout}
      arrange={arrange}
      connections={connections}
      shortcuts={shortcuts}
      render={(id, rect) => {
        const state = unavailable(id, ctl)
        return (
          <Page
            key={id}
            id={id}
            rect={rect}
            state={state}
            focus={() => {
              if (layout.focus !== id) arrange({ focus: id })
            }}
          >
            {(id === 'diagnostics' || id === 'logs' || (id === 'files' && !ctl.running) || !!token) && tool(id, !!rect && !state)}
          </Page>
        )
      }}
    >
      {children}
    </DockFrame>
  )
}
