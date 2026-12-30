import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import {
  BatteryMedium,
  Bluetooth,
  CheckCircle2,
  CircleAlert,
  Clock3,
  Monitor,
  PanelBottomOpen,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightOpen,
  Plus,
  RefreshCw,
  Settings,
  X,
  Watch,
} from 'lucide-react'
import { useDevice, type Controller } from './useDevice'
import { readPrefs, type Point, type Box, type Preferences } from './api'
import { Stage } from './Stage'
import { Dock, defaultSize, defaultTools, ids, type DockLayout, type Destination } from './Dock'
import { Dialogs, type DialogName } from './Dialogs'
import { Tooltips } from './Tooltips'
import './main.css'
import './dialogs.css'
import './controls.css'

type Layout = DockLayout & { sidebar: boolean }

function readLayout(): Layout {
  const saved = JSON.parse(localStorage.getItem('layout') ?? '{}')
  return {
    sidebar: true,
    position: 'right',
    mode: 'open',
    ...defaultSize,
    ...saved,
    tab: ids.includes(saved.tab) ? saved.tab : 'inspect',
    pinned: saved.pinned ?? defaultTools,
  }
}

function Logo() {
  return (
    <svg width="25" height="25" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M1 4h5.4L13 17.2 11.1 21h-1.6zM9.7 4H23l-8.2 16.4-2.1-4.3L17 7.7h-5.45z" />
    </svg>
  )
}

function Elapsed({ since }: { since: string }) {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [])
  const seconds = Math.max(0, Math.floor((now - Date.parse(since)) / 1000))
  return (
    <>
      {[Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
        .map((n) => String(n).padStart(2, '0'))
        .join(':')}
    </>
  )
}

const radios = {
  connected: '已连接',
  disconnected: '未连接',
  connecting: '连接中',
  lost: '连接中断',
  astrobox: 'AstroBox',
}
const panels = { awake: '已点亮', off: '已熄灭', always_on: '息屏显示' }

function StatusBar({ ctl, show }: { ctl: Controller; show: (target: Destination) => void }) {
  const { running, busy, status, battery, token } = ctl
  const fault = status?.fault || status?.boot?.error?.message
  const label = busy
    ? { stop: '关机中', restart: '重启中', start: '开机中' }[busy] || '连接中'
    : !running
      ? '已关机'
      : fault
        ? '异常'
        : status?.boot?.state === 'starting'
          ? '启动中'
          : token
            ? '运行中'
            : '未连接'
  return (
    <div className="status-bar">
      <button
        className="state"
        data-hint={fault || '查看设备诊断'}
        onClick={() => show({ tab: 'diagnostics' })}
      >
        <i className={fault ? 'fault' : running ? 'lit' : ''} />
        {label}
      </button>
      {running && (
        <>
          {status?.started && (
            <button
              className="duration"
              data-hint="运行时间 · 查看设备诊断"
              onClick={() => show({ tab: 'diagnostics' })}
            >
              <Clock3 />
              <Elapsed since={status.started} />
            </button>
          )}
          {status?.panel && status.boot?.state === 'ready' && (
            <button
              className="panel-state"
              data-hint="查看硬件状态"
              onClick={() => show({ tab: 'hardware', section: 'display' })}
            >
              <Monitor />
              {panels[status.panel]}
            </button>
          )}
          {battery && (
            <button
              onClick={() => show({ tab: 'hardware', section: 'battery' })}
              data-hint={ctl.hardwareError || '模拟电池输入，系统电量由固件计算'}
            >
              <BatteryMedium />
              模拟 {battery}
            </button>
          )}
          {status?.bluetooth && (
            <button onClick={() => show({ tab: 'phone' })} data-hint="蓝牙与手机通信">
              <Bluetooth />
              {radios[status.bluetooth]}
            </button>
          )}
        </>
      )}
    </div>
  )
}

function Workspace({
  ctl,
  open,
  dark,
  prefs,
  change,
  layout,
  arrange,
}: {
  ctl: Controller
  open: (id: DialogName) => void
  dark: boolean
  prefs: Preferences
  change: (v: Partial<Preferences>) => void
  layout: Layout
  arrange: (v: Partial<Layout>) => void
}) {
  const [mark, setMark] = useState<Box | null>(null)
  const [pick, setPick] = useState<Point | null>(null)
  const [destination, setDestination] = useState<Destination>()
  const name = ctl.current!.display_name
  const fault = ctl.status?.fault || ctl.status?.boot?.error?.message
  const ShowTools = layout.position === 'right' ? PanelRightOpen : PanelBottomOpen
  return (
    <>
      <header className="workspace-bar">
        {!layout.sidebar && (
          <button className="icon" aria-label="显示设备栏" onClick={() => arrange({ sidebar: true })}>
            <PanelLeftOpen />
          </button>
        )}
        <h2 title={name}>{name}</h2>
        {name !== ctl.model!.name && <span className="model-name">{ctl.model!.name}</span>}
        <div className="spacer" />
        <StatusBar
          ctl={ctl}
          show={(target) => {
            setDestination(target)
            arrange({ tab: target.tab, mode: layout.mode === 'closed' ? 'open' : layout.mode })
          }}
        />
        {layout.mode === 'closed' && (
          <button className="show-tools" data-hint="展开调试工具" onClick={() => arrange({ mode: 'open' })}>
            <ShowTools />
            调试工具
          </button>
        )}
      </header>
      {fault && <div className="boot-error error-line">{fault}</div>}
      <div className="workbench" data-position={layout.position} data-mode={layout.mode}>
        <Stage
          ctl={ctl}
          prefs={prefs}
          open={open}
          mark={layout.mode !== 'closed' && layout.tab === 'inspect' ? mark : null}
          onPick={(point) => {
            setPick(point)
            arrange({ tab: 'inspect', mode: 'open' })
          }}
          onSkin={() => change({ skin: !prefs.skin })}
        />
        <Dock
          destination={destination}
          shortcuts={prefs.shortcuts}
          ctl={ctl}
          pick={pick}
          onMark={setMark}
          layout={layout}
          arrange={arrange}
          dark={dark}
          raw={prefs.raw}
        />
      </div>
    </>
  )
}

function App() {
  const [layout, setLayout] = useState(readLayout)
  const ctl = useDevice(layout.mode !== 'closed' && layout.tab === 'hardware')
  const { current, catalogue, loaded, running, busy, notice } = ctl
  const [page, open] = useState<DialogName>()
  const [prefs, setPrefs] = useState(readPrefs)
  const arrange = (part: Partial<Layout>) => setLayout((prev) => ({ ...prev, ...part }))
  useEffect(() => {
    if (!prefs.shortcuts || page) return
    function onKey(e: KeyboardEvent) {
      if (e.defaultPrevented || !e.ctrlKey || e.altKey || e.repeat || e.isComposing) return
      if (!e.shiftKey && current && /^Digit[1-8]$/.test(e.code) && !(e.target as Element).closest('.popup')) {
        e.preventDefault()
        e.stopPropagation()
        arrange({
          tab: ids[Number(e.code.slice(-1)) - 1],
          mode: layout.mode === 'closed' ? 'open' : layout.mode,
        })
        return
      }
      if (
        e.code === 'KeyF' &&
        !e.shiftKey &&
        layout.mode !== 'closed' &&
        !(e.target as Element).closest('.popup')
      ) {
        const field = document.querySelector<HTMLInputElement>(
          '.tool-page:not([hidden]) .tool-content:not([inert]) input[data-search]:enabled',
        )
        if (field?.getClientRects().length) {
          e.preventDefault()
          field.select()
        }
        return
      }
      if ((e.target as Element).closest('input, textarea, [contenteditable], .xterm, .popup')) return
      if (e.code === 'KeyS' && e.shiftKey && ctl.token) ctl.operate('capture', prefs.raw, prefs.screenshotDir)
      else if (e.code === 'Comma' && !e.shiftKey && catalogue.models.length) open('settings')
      else if (e.code === 'KeyB' && !e.shiftKey) arrange({ sidebar: !layout.sidebar })
      else return
      e.preventDefault()
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [prefs, page, ctl.token, current, layout.mode, layout.sidebar, catalogue.models.length])
  useEffect(() => {
    localStorage.setItem('layout', JSON.stringify(layout))
  }, [layout])
  const [system, setSystem] = useState(() => matchMedia('(prefers-color-scheme: dark)').matches)
  useEffect(() => {
    const query = matchMedia('(prefers-color-scheme: dark)')
    const listener = () => setSystem(query.matches)
    query.addEventListener('change', listener)
    return () => query.removeEventListener('change', listener)
  }, [])
  const dark = prefs.theme === 'dark' || (prefs.theme === 'auto' && system)
  const change = (part: Partial<Preferences>) => {
    const next = { ...prefs, ...part }
    localStorage.setItem('preferences', JSON.stringify(next))
    setPrefs(next)
  }
  return (
    <div className="app" data-theme={dark ? 'dark' : 'light'}>
      <Tooltips />
      <aside className="rail" hidden={!layout.sidebar}>
        <div className="brand">
          <Logo />
          VelaLab 模拟器
          <div className="spacer" />
          <button className="icon" aria-label="隐藏设备栏" onClick={() => arrange({ sidebar: false })}>
            <PanelLeftClose />
          </button>
        </div>
        <header>
          <h3>我的设备</h3>
          <div className="spacer" />
          <button
            className="icon"
            aria-label="刷新设备列表"
            disabled={!!busy}
            onClick={() => void ctl.refresh().catch(ctl.fail)}
          >
            <RefreshCw />
          </button>
          <button
            className="icon"
            aria-label="新建设备"
            disabled={!!busy || !loaded}
            onClick={() => open('new')}
          >
            <Plus />
          </button>
        </header>
        <nav className="devices">
          {catalogue.items.map((d) => {
            const selected = d.instance === current?.instance
            const [w, h] = d.screen
            return (
              <button
                key={d.instance}
                aria-current={selected}
                disabled={!!busy}
                onClick={() => {
                  if (!selected) ctl.select(d)
                }}
              >
                <span className={'glyph ' + (w === h ? 'round' : h > w * 2 ? 'band' : 'rect')} />
                <span className="device-label">
                  <strong title={d.display_name}>{d.display_name}</strong>
                  <small>{d.display_name === d.model_name ? '固件 ' + d.version : d.model_name}</small>
                </span>
                <i className={(selected ? running : d.pid) ? 'lit' : ''} />
              </button>
            )
          })}
        </nav>
        <button className="settings-btn" onClick={() => open('settings')} disabled={!catalogue.models.length}>
          <Settings />
          设置
          {prefs.shortcuts && <kbd>Ctrl + ,</kbd>}
        </button>
      </aside>
      <div className="workspace">
        {current && ctl.model ? (
          <Workspace
            key={ctl.key}
            layout={layout}
            arrange={arrange}
            ctl={ctl}
            open={open}
            dark={dark}
            prefs={prefs}
            change={change}
          />
        ) : (
          loaded && (
            <div className="blank">
              {!layout.sidebar && (
                <button
                  className="icon restore-rail"
                  aria-label="显示设备栏"
                  onClick={() => arrange({ sidebar: true })}
                >
                  <PanelLeftOpen />
                </button>
              )}
              <Watch size={46} strokeWidth={1.25} />
              <h1>{catalogue.items.length ? '选择设备' : '创建第一台设备'}</h1>
              <p>{catalogue.items.length ? '从设备栏选择要查看的设备。' : '选择设备型号，在本机启动模拟器。'}</p>
              <button className="primary" disabled={!catalogue.models.length} onClick={() => open('new')}>
                <Plus />
                新建设备
              </button>
            </div>
          )
        )}
        {notice && (
          <div className={'notice' + (notice.bad ? ' bad' : '')} role="status">
            {notice.bad ? <CircleAlert /> : <CheckCircle2 />}
            <span>{notice.text}</span>
            <button className="icon" aria-label="关闭提示" onClick={() => ctl.setNotice(undefined)}>
              <X />
            </button>
          </div>
        )}
      </div>
      {page && (
        <Dialogs
          key={page + ':' + ctl.key}
          ctl={ctl}
          page={page}
          onPage={open}
          prefs={prefs}
          change={change}
          resetLayout={() =>
            arrange({
              ...defaultSize,
              pinned: defaultTools,
              tab: 'inspect',
              mode: 'open',
              position: 'right',
              sidebar: true,
            })
          }
        />
      )}
    </div>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
