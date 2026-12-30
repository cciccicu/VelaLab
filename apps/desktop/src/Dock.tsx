import { lazy, Suspense, useEffect, useState, type ReactNode } from 'react'
import {
  Check,
  ChevronsRight,
  Maximize,
  Minimize,
  PanelBottom,
  PanelRight,
  Bug,
  CircuitBoard,
  Folder,
  ListTree,
  Logs,
  Package,
  Radio,
  Smartphone,
  Stethoscope,
  TerminalSquare,
  X,
} from 'lucide-react'
import { ActionMenu } from './ActionMenu'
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
  nsh: ['NSH', TerminalSquare],
  logs: ['日志', Logs],
  files: ['设备文件', Folder],
  resources: ['应用与资源', Package],
  hardware: ['硬件模拟', CircuitBoard],
  phone: ['手机通信', Smartphone],
  diagnostics: ['诊断', Stethoscope],
  gdb: ['GDB', Bug],
  uart: ['UART', Radio],
} as const
type Tab = keyof typeof tabs
const ids = Object.keys(tabs) as Tab[]
export const defaultSize = { width: 460, height: 290 }
export type DockLayout = {
  position: 'right' | 'bottom'
  mode: 'open' | 'closed' | 'full'
  tab: Tab
  width: number
  height: number
}

interface Props {
  ctl: Controller
  layout: DockLayout
  arrange: (change: Partial<DockLayout>) => void
  onMark: (b: Box | null) => void
  pick: Point | null
  dark: boolean
  raw: boolean
}

function Page({ active, children }: { active: boolean; children: ReactNode }) {
  const [visited, setVisited] = useState(false)
  useEffect(() => {
    if (active) setVisited(true)
  }, [active])
  return active || visited ? (
    <div hidden={!active} className="tool-page">
      <Suspense>{children}</Suspense>
    </div>
  ) : null
}

export function Dock({ ctl, layout, arrange, pick, onMark, dark, raw }: Props) {
  const { position, tab, mode } = layout
  const side = position === 'right'
  const full = mode === 'full'
  const active = mode === 'closed' ? null : tab
  const axis = side ? 'width' : 'height'
  const [drag, setDrag] = useState<number>()
  const { token, status, instance } = ctl
  const xring = !!ctl.model?.xring
  const ready = status?.boot?.state === 'ready'
  const tool = (id: Tab) => {
    const props = { token, active: active === id }
    const connected = { token, active: props.active && status?.boot?.state !== 'starting' }
    switch (id) {
      case 'inspect':
        return <Inspector {...connected} awake={status?.panel !== 'off'} pick={pick} onMark={onMark} />
      case 'hardware':
        return (
          <Hardware
            token={token}
            readings={ctl.readings}
            refreshHardware={ctl.refreshHardware}
            hardwareError={ctl.hardwareError}
            xring={xring}
            restarting={!!ctl.busy}
            restartAt={(level) => void ctl.power('restart', level)}
          />
        )
      case 'files':
        return <Files {...connected} />
      case 'resources':
        return <Resources {...connected} />
      case 'phone':
        return <Phone {...connected} xring={xring} />
      case 'diagnostics':
        return <Diagnostics {...props} raw={raw} instance={instance} />
      default:
        return <Terminal {...props} instance={instance} kind={id} dark={dark} ready={ready} />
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
        {ids.map((id) => (
          <button
            key={id}
            className="tool-tab"
            aria-pressed={active === id}
            onClick={() => arrange({ tab: id })}
          >
            {tabs[id][0]}
          </button>
        ))}
        <ActionMenu title="全部调试工具" icon={<ChevronsRight />}>
          {ids.map((id) => {
            const [label, Icon] = tabs[id]
            return (
              <button key={id} onClick={() => arrange({ tab: id })}>
                <Icon />
                {label}
                {tab === id && <Check className="menu-check" />}
              </button>
            )
          })}
        </ActionMenu>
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
      <div className="tool-area" key={ctl.key}>
        {ids.map((id) => (
          <Page key={id} active={id === active}>
            {tool(id)}
          </Page>
        ))}
      </div>
    </section>
  )
}
