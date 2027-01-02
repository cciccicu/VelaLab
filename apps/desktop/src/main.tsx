import { useCallback, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke } from '@tauri-apps/api/core'
import {
  BatteryMedium,
  Bluetooth,
  CheckCircle2,
  CircleAlert,
  Clock3,
  Copy,
  Ellipsis,
  Eraser,
  Settings2,
  Trash2,
  Monitor,
  PanelBottom,
  Bug,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRight,
  Plus,
  RefreshCw,
  Settings,
  X,
  Watch,
} from 'lucide-react'
import { useDevice, type Controller } from './useDevice'
import { readPrefs, type Device, type Point, type Box, type Preferences } from './api'
import { Stage } from './Stage'
import { ActionMenu } from './ActionMenu'
import { ConfirmDrop, useInstaller } from './Installer'
import { Dock, type Destination } from './Dock'
import { defaultLayout, ids, openTab, supportsTool, toggleArea, visible, type Layout, type Tab } from './dockLayout'
import { ToolMenu } from './DockFrame'
import { Dialogs, type DialogName } from './Dialogs'
import { Tooltips } from './Tooltips'
import { modified, modifier } from './platform'
import './main.css'
import './dialogs.css'
import './controls.css'

function readLayout(key: string): Layout {
  const saved = localStorage.getItem(key)
  return saved ? JSON.parse(saved) : defaultLayout()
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
  const { running, busy, binding, status, battery, token } = ctl
  const fault = status?.fault || status?.boot?.error?.message
  const booting = busy === 'start' || busy === 'restart' || binding || (running && status?.boot?.state === 'starting')
  const label = busy
    ? { stop: '关机中', restart: '重启中', start: '开机中' }[busy] || '连接中'
    : binding
      ? '连接中'
      : !running
        ? '已关机'
        : fault
          ? '异常'
          : status?.paused
            ? '已暂停'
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
        <i className={fault ? 'fault' : booting ? 'booting' : running ? 'lit' : ''} />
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
          {!ctl.current?.official && status?.panel && status.boot?.state === 'ready' && (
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

function DeviceRow({ device, ctl, open }: {
  device: Device
  ctl: Controller
  open: (id: DialogName) => void
}) {
  const anchor = useRef<HTMLButtonElement>(null)
  const selected = ctl.instance === device.instance
  const running = selected ? ctl.running : !!device.pid
  const [w, h] = device.screen
  function select() {
    if (!selected) ctl.select(device)
  }
  function manage(action: DialogName) {
    select()
    open(action)
  }
  return (
    <div className="device-row" onContextMenu={(event) => {
      event.preventDefault()
      if (anchor.current?.getAttribute('aria-expanded') !== 'true') anchor.current?.click()
    }}>
      <button className="device-select" aria-current={selected} disabled={!!ctl.busy} onClick={select}>
        <span className={'glyph ' + (w === h ? 'round' : h > w * 2 ? 'band' : 'rect')} />
        <span className="device-label">
          <strong title={device.display_name}>{device.display_name}</strong>
          <small>{device.official ? '官方 SDK · ' + device.version : device.display_name === device.model_name ? '固件 ' + device.version : device.model_name}</small>
        </span>
        <i className={running ? 'lit' : ''} />
      </button>
      <ActionMenu title={'管理 ' + device.display_name} anchor={anchor} icon={<Ellipsis />} disabled={!!ctl.busy}>
        {!device.official && (
          <>
            <button onClick={() => manage('config')}><Settings2 />实例配置</button>
            <button disabled={running} onClick={() => manage('clone')}><Copy />克隆设备</button>
            <button disabled={running} className="danger" onClick={() => manage('reset')}><Eraser />恢复出厂设置</button>
          </>
        )}
        <button disabled={running} className="danger" onClick={() => manage('delete')}><Trash2 />删除设备</button>
        {running && <small className="device-menu-note">{device.official ? '关机后可删除设备' : '关机后可修改配置、克隆、重置或删除'}</small>}
      </ActionMenu>
    </div>
  )
}

function Workspace({
  ctl,
  open,
  dark,
  prefs,
  layout,
  arrange,
}: {
  ctl: Controller
  open: (id: DialogName) => void
  dark: boolean
  prefs: Preferences
  layout: Layout
  arrange: (v: Partial<Layout>) => void
}) {
  const [mark, setMark] = useState<Box | null>(null)
  const [pick, setPick] = useState<Point | null>(null)
  const [destination, setDestination] = useState<Destination>()
  const name = ctl.current!.display_name
  const installer = useInstaller(ctl)
  const fault = ctl.status?.fault || ctl.status?.boot?.error?.message
  const [connections, setConnections] = useState<Partial<Record<Tab, boolean>>>({})
  useEffect(() => {
    setMark(null)
    setPick(null)
    setConnections({})
  }, [ctl.token])
  const onConnection = useCallback((id: Tab, online: boolean) => {
    setConnections((prev) => ({ ...prev, [id]: online }))
  }, [])
  const right = !!layout.right.root && !layout.right.hidden
  const bottom = !!layout.bottom.root && !layout.bottom.hidden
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
            arrange(openTab(layout, target.tab))
          }}
        />
        {connections.gdb && (
          <button
            className="gdb-status"
            data-hint="GDB 已连接，设备可能暂停。点击查看或断开"
            onClick={() => arrange(openTab(layout, 'gdb'))}
          >
            <Bug />
            GDB
          </button>
        )}
        <div className="area-controls">
          {!right && !bottom && (
            <ToolMenu
              official={!!ctl.current?.official}
              layout={layout}
              arrange={arrange}
              shortcuts={prefs.shortcuts}
              connections={connections}
            />
          )}
          <button
            className="icon"
            aria-label={bottom && !layout.full ? '收起底栏' : '显示底栏'}
            aria-pressed={bottom && !layout.full}
            onClick={() => arrange(toggleArea(layout, 'bottom'))}
          >
            <PanelBottom />
          </button>
          <button
            className="icon"
            aria-label={right && !layout.full ? '收起右侧栏' : '显示右侧栏'}
            aria-pressed={right && !layout.full}
            onClick={() => arrange(toggleArea(layout, 'right'))}
          >
            <PanelRight />
          </button>
        </div>
      </header>
      {fault && <div className="boot-error error-line">{fault}</div>}
      <Dock
        installer={installer}
        destination={destination}
        shortcuts={prefs.shortcuts}
        ctl={ctl}
        pick={pick}
        onMark={setMark}
        layout={layout}
        arrange={arrange}
        dark={dark}
        raw={prefs.raw}
        connections={connections}
        onConnection={onConnection}
      >
        <Stage
          ctl={ctl}
          prefs={prefs}
          open={open}
          mark={visible(layout, 'inspect') ? mark : null}
          onPick={(point) => {
            setPick(point)
            arrange(openTab(layout, 'inspect'))
          }}
          installer={installer}
        />
      </Dock>
      {installer.pending && <ConfirmDrop installer={installer} name={name} />}
      {installer.percent !== undefined && (
        <div className="install-progress" role="status">
          <span>{installer.percent === 100 ? '等待设备确认' : installer.percent ? '正在传输资源' : '准备安装'} · {installer.percent}%</span>
          <progress aria-label="资源传输" value={installer.percent} max={100} />
        </div>
      )}
    </>
  )
}

function App() {
  const [stockLayout, setStockLayout] = useState(() => readLayout('workspaceLayout'))
  const [sdkLayout, setSdkLayout] = useState(() => readLayout('officialLayout'))
  const ctl = useDevice(visible(stockLayout, 'hardware'))
  const { current, catalogue, loaded, busy, notice } = ctl
  const official = !!current?.official
  const layout = official ? sdkLayout : stockLayout
  const setLayout = official ? setSdkLayout : setStockLayout
  const [page, setPage] = useState<DialogName>()
  const [settingsSection, setSettingsSection] = useState<string>()
  const open = useCallback((next?: DialogName, section?: string) => {
    setSettingsSection(next === 'settings' ? section : undefined)
    setPage(next)
  }, [])
  const [prefs, setPrefs] = useState(readPrefs)
  const arrange = (part: Partial<Layout>) => setLayout((prev) => ({ ...prev, ...part }))
  useEffect(() => {
    if (!prefs.shortcuts || page) return
    function onKey(e: KeyboardEvent) {
      if (e.defaultPrevented || document.querySelector('dialog[open]') || !modified(e) || e.altKey || e.repeat || e.isComposing) return
      if (!e.shiftKey && current && /^Digit[0-9]$/.test(e.code) && !(e.target as Element).closest('.popup')) {
        const tab = ids[(Number(e.code.slice(-1)) + 9) % 10]
        if (!supportsTool(tab, official)) return
        e.preventDefault()
        e.stopPropagation()
        if (tab !== layout.focus && e.target instanceof HTMLElement) e.target.blur()
        arrange(openTab(layout, tab))
        return
      }
      if (e.code === 'KeyF' && !e.shiftKey && current && !(e.target as Element).closest('.popup, .xterm')) {
        const field = Array.from(
          document.querySelectorAll<HTMLInputElement>(
            '[data-tool="' +
              layout.focus +
              '"]:not([hidden]) .tool-content:not([inert]) input[data-search]:enabled',
          ),
        ).find((input) => input.getClientRects().length)
        if (field) {
          e.preventDefault()
          field.focus()
          field.select()
        }
        return
      }
      if ((e.target as Element).closest('input, textarea, [contenteditable], .xterm, .popup')) return
      if (e.code === 'KeyS' && e.shiftKey && ctl.token) ctl.operate('capture', prefs.raw, prefs.screenshotDir)
      else if (e.code === 'Comma' && !e.shiftKey && catalogue.models.length) open('settings')
      else if (e.code === 'KeyJ' && current && !e.shiftKey) arrange(toggleArea(layout, 'bottom'))
      else if (e.code === 'KeyB' && !e.shiftKey) arrange({ sidebar: !layout.sidebar })
      else return
      e.preventDefault()
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [prefs, page, ctl.token, current, layout, catalogue.models.length])
  useEffect(() => {
    localStorage.setItem(official ? 'officialLayout' : 'workspaceLayout', JSON.stringify({ ...layout, full: null }))
  }, [layout, official])
  const [system, setSystem] = useState(() => matchMedia('(prefers-color-scheme: dark)').matches)
  useEffect(() => {
    void invoke<{ available: boolean; latest: string }>('check_update', { force: false })
      .then((info) => {
        if (info.available) {
          ctl.tell(`发现新版本 VelaLab ${info.latest}`, {
            label: '查看更新',
            onClick: () => open('settings', '更新'),
          })
        }
      })
      .catch(() => undefined)
  }, [open])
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
          {catalogue.items.map((device) => (
            <DeviceRow key={device.instance} device={device} ctl={ctl} open={open} />
          ))}
        </nav>
        <button className="settings-btn" onClick={() => open('settings')} disabled={!catalogue.models.length}>
          <Settings />
          设置
          {prefs.shortcuts && <kbd>{modifier} + ,</kbd>}
        </button>
      </aside>
      <div className="workspace">
        {current && ctl.model ? (
          <Workspace
            key={ctl.instance}
            layout={layout}
            arrange={arrange}
            ctl={ctl}
            open={open}
            dark={dark}
            prefs={prefs}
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
              <p>
                {catalogue.items.length ? '从设备栏选择要查看的设备。' : '选择设备型号，在本机启动模拟器。'}
              </p>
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
            {notice.action && (
              <button
                type="button"
                className="outline notice-action"
                onClick={() => {
                  const run = notice.action!.onClick
                  ctl.setNotice(undefined)
                  run()
                }}
              >
                {notice.action.label}
              </button>
            )}
            <button className="icon" aria-label="关闭提示" onClick={() => ctl.setNotice(undefined)}>
              <X />
            </button>
          </div>
        )}
      </div>
      {page && (
        <Dialogs
          key={
            page === 'new' || page === 'official'
              ? 'create'
              : page === 'settings'
                ? 'settings'
                : page + ':' + ctl.instance
          }
          ctl={ctl}
          page={page}
          initialSection={settingsSection}
          onPage={open}
          prefs={prefs}
          change={change}
          resetLayout={() => setLayout(defaultLayout)}
        />
      )}
    </div>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
