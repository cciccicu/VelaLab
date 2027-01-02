import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  Activity,
  Camera,
  LoaderCircle,
  PackagePlus,
  ChevronDown,
  ChevronUp,
  CircleArrowDown,
  Crosshair,
  Ellipsis,
  House,
  Minus,
  Moon,
  Plus,
  Power,
  PowerOff,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  Scan,
  Settings,
  Square,
  Sun,
  Watch,
} from 'lucide-react'
import type { DialogName } from './Dialogs'
import { useResourceDrop, type Installer } from './Installer'
import { useViewport } from './useViewport'
import { modified, modifier } from './platform'
import { ActionMenu } from './ActionMenu'
import { sendInput, type Box, type Point, type Preferences, type Skin } from './api'
import type { Controller } from './useDevice'

interface Props {
  ctl: Controller
  prefs: Preferences
  mark: Box | null
  onPick: (p: Point) => void
  open: (id: DialogName) => void
  installer: Installer
}

const keys = {
  home: ['主键', House],
  down: ['下键', CircleArrowDown],
  sport: ['运动键', Activity],
} as const

// Cache loaded skins per model so switching or restarting never flashes a bare frame.
const skinCache = new Map<string, Skin | null>()

export function Stage({ ctl, prefs, mark, onPick, open, installer }: Props) {
  const { model, frame, frameError, token, fail, running, busy, binding, status, operate } = ctl
  const [skin, setSkin] = useState<Skin | null>(() => (model && !model.official ? (skinCache.get(model.id) ?? null) : null))
  const [picking, setPicking] = useState(false)
  const [ready, setReady] = useState(false)
  const canvas = useRef<HTMLCanvasElement>(null)
  const pointer = useRef<number | null>(null)
  const lastPoint = useRef<[number, number] | null>(null)
  const endScroll = useRef<() => void>(() => {})
  const keyStart = useRef(0)
  const [w, h] = model!.screen
  const official = model!.official
  const drop = useResourceDrop(installer)
  const skinKey = 'skin/' + ctl.instance
  const [showSkin, setShowSkin] = useState(() => localStorage.getItem(skinKey) !== 'false')
  const shell = showSkin && !prefs.raw ? skin : null
  const body = shell ?? { width: w, height: h, x: 0, y: 0 }
  const {
    scale,
    measured,
    adjust,
    auto,
    reset,
    transform,
    frame: viewport,
  } = useViewport(ctl.instance, body.width, body.height)
  const tokenRef = useRef(token)
  tokenRef.current = token
  const send = (event: object) => {
    if (token) void sendInput(token, event).catch(fail)
  }
  const booting = status?.boot?.state === 'starting'
  const sleep = status?.panel === 'off'
  const online = !!token && !busy && !status?.paused && (!official || status?.boot?.state === 'ready')
  useEffect(() => {
    let live = true
    if (official) {
      setSkin(null)
      return
    }
    if (skinCache.has(model!.id)) {
      setSkin(skinCache.get(model!.id) ?? null)
      return
    }
    setSkin(null)
    invoke<Skin | null>('skin', { model: model!.id })
      .then((s) => {
        skinCache.set(model!.id, s)
        if (live) setSkin(s)
      })
      .catch((e) => {
        if (live) fail(e)
      })
    return () => {
      live = false
    }
  }, [model!.id, official])
  useEffect(() => {
    if (!picking) return
    const cancel = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setPicking(false)
    }
    window.addEventListener('keydown', cancel)
    return () => window.removeEventListener('keydown', cancel)
  }, [picking])
  useEffect(() => {
    const el = canvas.current
    if (!el) return
    type Gesture = {
      x: number
      y: number
      last: [number, number]
      timer: number
      movedAt: number
      peak: number
      prevMag: number
      decay: number
    }
    let gesture: Gesture | null = null
    // After lifting early on OS momentum or edge clamp, swallow the remaining
    // decaying inertial wheel events so they never trigger a phantom second touch.
    let coast: { timer: number; prevMag: number; signX: number; signY: number } | null = null
    const clearCoast = () => {
      if (!coast) return
      clearTimeout(coast.timer)
      coast = null
    }
    const finish = (enterCoast = false, mag = 0, signX = 0, signY = 0) => {
      if (!gesture) return
      clearTimeout(gesture.timer)
      gesture = null
      if (tokenRef.current === token) send({ kind: 'up' })
      if (enterCoast) {
        clearCoast()
        coast = {
          prevMag: mag,
          signX,
          signY,
          timer: window.setTimeout(clearCoast, 140),
        }
      }
    }
    endScroll.current = () => {
      clearCoast()
      finish(false)
    }
    const wheel = (e: WheelEvent) => {
      if (modified(e) || e.ctrlKey) {
        clearCoast()
        finish(false)
        return
      }
      if (!e.deltaX && !e.deltaY) return
      // Keep an in-progress pixel-mode trackpad gesture intact even when a
      // fast vertical flick spikes past 40 px with integer deltaY.
      const precise =
        e.deltaMode === 0 &&
        (gesture !== null ||
          coast !== null ||
          e.deltaX !== 0 ||
          !Number.isInteger(e.deltaY) ||
          Math.abs(e.deltaY) < 40)
      if (!precise) {
        clearCoast()
        finish(false)
        if (online && model!.crown && e.deltaY) {
          e.preventDefault()
          send({ kind: 'wheel', steps: Math.sign(e.deltaY) })
        }
        return
      }
      if (!online || frameError || !ready || picking || pointer.current != null) return
      e.preventDefault()
      const mag = Math.hypot(e.deltaX, e.deltaY)
      const signX = Math.sign(e.deltaX)
      const signY = Math.sign(e.deltaY)
      if (coast) {
        const reversed =
          (coast.signX !== 0 && signX !== 0 && signX !== coast.signX) ||
          (coast.signY !== 0 && signY !== 0 && signY !== coast.signY)
        const reaccelerated = mag > coast.prevMag * 1.5 + 4
        if (!reversed && !reaccelerated) {
          coast.prevMag = Math.min(coast.prevMag, mag)
          clearTimeout(coast.timer)
          coast.timer = window.setTimeout(clearCoast, 140)
          return
        }
        clearCoast()
      }
      const r = el.getBoundingClientRect()
      if (!r.width || !r.height) return
      const now = performance.now()
      if (!gesture) {
        const x = e.clientX - r.left
        const y = e.clientY - r.top
        const p = localPoint(x, y, r)
        gesture = { x, y, last: p, timer: 0, movedAt: now, peak: mag, prevMag: mag, decay: 0 }
        send({ kind: 'down', xy: p, raw: prefs.raw })
      } else {
        gesture.peak = Math.max(gesture.peak, mag)
        if (mag <= gesture.prevMag + 0.5) gesture.decay += 1
        else gesture.decay = 0
        gesture.prevMag = mag
      }
      gesture.x = Math.max(0, Math.min(r.width, gesture.x - e.deltaX))
      gesture.y = Math.max(0, Math.min(r.height, gesture.y - e.deltaY))
      const p = localPoint(gesture.x, gesture.y, r)
      if (p[0] !== gesture.last[0] || p[1] !== gesture.last[1]) {
        gesture.last = p
        gesture.movedAt = now
        send({ kind: 'move', xy: p })
      }
      // Lift early when OS momentum decays after a flick or when clamped at the edge,
      // so the firmware's own fling/snap animation runs immediately.
      const edgeStalled = now - gesture.movedAt > 60
      const momentumTail = gesture.peak >= 12 && gesture.decay >= 3 && mag < gesture.peak * 0.25
      if (edgeStalled || momentumTail) {
        finish(true, mag, signX, signY)
        return
      }
      clearTimeout(gesture.timer)
      gesture.timer = window.setTimeout(() => finish(false), 70)
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => {
      el.removeEventListener('wheel', wheel)
      clearCoast()
      finish(false)
      endScroll.current = () => {}
    }
  }, [online, token, frameError, ready, picking, prefs.raw, w, h, model!.crown])
  // Reset canvas readiness when a session ends so restarts fade in cleanly without stale frames.
  useEffect(() => {
    if (!token) setReady(false)
  }, [token])
  // Keep just the newest frame. Painting stays independent of React renders.
  useLayoutEffect(() => {
    const ctx = canvas.current!.getContext('2d', { alpha: false })!
    const pixels = ctx.createImageData(w, h)
    const rgba = pixels.data
    let scheduled = 0,
      first = true
    const paint = () => {
      scheduled = 0
      if (!frame.last) return
      const rgb = new Uint8Array(frame.last)
      for (let i = 0, p = 0; i < rgb.length; i += 3, p += 4) {
        rgba[p] = rgb[i]
        rgba[p + 1] = rgb[i + 1]
        rgba[p + 2] = rgb[i + 2]
        rgba[p + 3] = 255
      }
      ctx.putImageData(pixels, 0, 0)
      if (first) {
        first = false
        setReady(true)
      }
    }
    frame.draw = () => {
      if (!scheduled) scheduled = requestAnimationFrame(paint)
    }
    if (frame.last) paint()
    return () => {
      cancelAnimationFrame(scheduled)
      delete frame.draw
    }
  }, [w, h, frame, token])
  function localPoint(x: number, y: number, r: DOMRect): [number, number] {
    return [
      Math.max(0, Math.min(w - 1, Math.floor((x * w) / r.width))),
      Math.max(0, Math.min(h - 1, Math.floor((y * h) / r.height))),
    ]
  }
  function coords(e: PointerEvent<HTMLCanvasElement>) {
    const r = e.currentTarget.getBoundingClientRect()
    return localPoint(e.clientX - r.left, e.clientY - r.top, r)
  }
  function down(e: PointerEvent<HTMLCanvasElement>) {
    if (status?.paused || e.button === 1 || !token || frameError || !ready || pointer.current != null) return
    endScroll.current()
    const [x, y] = coords(e)
    if (e.button === 2 || picking) {
      if (official || status?.panel !== 'awake') return
      onPick({ x, y })
      setPicking(false)
      return
    }
    if (e.button !== 0) return
    pointer.current = e.pointerId
    lastPoint.current = [x, y]
    e.currentTarget.setPointerCapture(e.pointerId)
    send({ kind: 'down', xy: [x, y], raw: prefs.raw })
  }
  function up(e: PointerEvent) {
    if (pointer.current === e.pointerId) {
      pointer.current = null
      lastPoint.current = null
      send({ kind: 'up' })
    }
  }
  return (
    <main className="stage" {...drop} data-drop={official ? '松开以安装快应用' : '松开以安装资源'}>
      <div className="stage-viewport">
        <div {...viewport}>
          <div
            className="watch-body"
            style={{
              width: body.width * scale,
              height: body.height * scale,
              transform,
              opacity: measured ? 1 : 0,
            }}
          >
            {shell && <img src={shell.body} draggable={false} className="skin-img" />}
            <div
              className="glass"
              style={{
                left: body.x * scale,
                top: body.y * scale,
                width: w * scale,
                height: h * scale,
                borderRadius: prefs.raw ? 0 : model!.radius * scale,
              }}
            >
              <canvas
                ref={canvas}
                width={w}
                height={h}
                className={picking ? 'aim' : ''}
                style={{ opacity: token && ready && !frameError && !busy ? 1 : 0 }}
                onPointerDown={down}
                onPointerMove={(e) => {
                  if (e.pointerId !== pointer.current) return
                  const p = coords(e)
                  if (lastPoint.current && lastPoint.current[0] === p[0] && lastPoint.current[1] === p[1]) return
                  lastPoint.current = p
                  send({ kind: 'move', xy: p })
                }}
                onPointerUp={up}
                onPointerCancel={up}
                onLostPointerCapture={up}
                onContextMenu={(e) => e.preventDefault()}
              />
              {token && !frameError && mark && !sleep && (
                <div
                  className="highlight"
                  style={{
                    left: mark[0] * scale,
                    top: mark[1] * scale,
                    width: (mark[2] - mark[0] + 1) * scale,
                    height: (mark[3] - mark[1] + 1) * scale,
                  }}
                />
              )}
            </div>
          </div>
          {(!token || frameError || !ready || booting || sleep || status?.paused || !!busy || binding) && (
            <div className="screen-cta">
              {busy === 'start' || busy === 'restart' ? (
                <span className="cta-pill">
                  <LoaderCircle className="spin" />
                  {official ? '正在启动官方模拟器…' : busy === 'restart' ? '正在重启…' : '正在开机…'}
                </span>
              ) : busy === 'stop' || busy === 'force' ? (
                <span className="cta-pill">
                  <LoaderCircle className="spin" />
                  正在关机…
                </span>
              ) : binding ? (
                <span className="cta-pill">
                  <LoaderCircle className="spin" />
                  连接中…
                </span>
              ) : !token ? (
                <button disabled={!!ctl.busy} onClick={() => void ctl.power(running ? 'connect' : 'start')}>
                  <Power />
                  {ctl.busy ? '处理中' : running ? '连接' : '开机'}
                </button>
              ) : status?.paused ? (
                <button onClick={() => operate('resume')}>
                  <Play />
                  继续运行
                </button>
              ) : frameError ? (
                <button title={frameError} onClick={ctl.reconnectFrames}>
                  <RefreshCw />
                  重连画面
                </button>
              ) : booting || !ready ? (
                <span className="cta-pill">
                  <LoaderCircle className="spin" />
                  {booting ? '启动中…' : '连接中…'}
                </span>
              ) : (
                <button onClick={() => ctl.operate('wake')}>
                  <Sun />
                  唤醒
                </button>
              )}
            </div>
          )}
        </div>
        <div
          role="toolbar"
          aria-label="设备操作"
          aria-orientation="vertical"
          className="device-tools"
          style={{ left: 'calc(50% + min(50%, ' + (body.width * scale) / 2 + 'px) + 18px)' }}
        >
          <button
            className="icon"
            aria-label={running ? '关机' : '开机'}
            disabled={!!busy}
            onClick={() => void ctl.power(running ? 'stop' : 'start')}
          >
            <Power />
          </button>
          {running && !token && !binding && !busy && (
            <button
              className="icon"
              aria-label="连接当前会话"
              disabled={!!busy}
              onClick={() => void ctl.power('connect')}
            >
              <RefreshCw />
            </button>
          )}
          {!official && <>
            <button
              className="icon"
              aria-label={status?.panel === 'awake' ? '关闭屏幕' : '唤醒屏幕'}
              disabled={!online || booting}
              onClick={() => operate(status?.panel === 'awake' ? 'screen_off' : 'wake')}
            >
              {status?.panel === 'awake' ? <Moon /> : <Sun />}
            </button>
          </>}
          {model!.buttons.map((id) => {
            const [title, Icon] = keys[id]
            return (
              <button
                key={id}
                className="icon"
                disabled={!online}
                aria-label={title}
                data-hint={title + ' · 按住后松开可发送长按'}
                onPointerDown={(e) => {
                  keyStart.current = e.timeStamp
                }}
                onClick={(e) => {
                  const duration = e.detail ? Math.round(e.timeStamp - keyStart.current) : 100
                  operate(id, false, undefined, Math.min(10000, Math.max(100, duration)))
                }}
              >
                <Icon />
              </button>
            )
          })}
          {model!.crown &&
            [-1, 1].map((steps) => (
              <button
                key={steps}
                className="icon"
                disabled={!online}
                aria-label={steps > 0 ? '向下旋转表冠' : '向上旋转表冠'}
                onClick={() => void sendInput(token, { kind: 'wheel', steps }).catch(fail)}
              >
                {steps > 0 ? <ChevronDown /> : <ChevronUp />}
              </button>
            ))}
          <i />
          <button
            className="icon"
            aria-label={installer.busy ? '正在安装…' : '安装资源'}
            data-hint={official ? '安装资源 · 选择或拖入 RPK' : '安装资源 · 选择或拖入快应用、表盘或 Canopus 模块'}
            disabled={!installer.enabled}
            onClick={installer.pick}
          >
            {installer.busy ? <LoaderCircle className="spin" /> : <PackagePlus />}
          </button>
          <button
            className="icon"
            aria-label={prefs.shortcuts ? '截取屏幕 · ' + modifier + '+Shift+S' : '截取屏幕'}
            disabled={!token || !!busy}
            onClick={() => operate('capture', prefs.raw, prefs.screenshotDir)}
          >
            <Camera />
          </button>
          {!official && <>
            <button
              className="icon"
              aria-label="拾取控件 · 也可右键点击设备画面"
              disabled={!online || status?.panel !== 'awake'}
              aria-pressed={picking}
              onClick={() => setPicking(!picking)}
            >
              <Crosshair />
            </button>
            <button className="icon" aria-label="设备系统设置" disabled={!online || status?.boot?.state !== 'ready'} onClick={() => open('system')}>
              <Settings />
            </button>
          </>}
          {running && (
            <ActionMenu title="更多设备操作" icon={<Ellipsis />} placement="left">
              {!official && <>
                <button disabled={!online || booting} onClick={() => operate('keep_awake_on')}><Sun />开启调试常亮</button>
                <button disabled={!online || booting} onClick={() => operate('keep_awake_off')}><Moon />恢复自动熄屏</button>
              </>}
              <button disabled={!token || !!busy} onClick={() => operate(status?.paused ? 'resume' : 'pause')}>
                {status?.paused ? <Play /> : <Pause />}
                {status?.paused ? '继续运行' : '暂停运行'}
              </button>
              {!official && (
                <button disabled={!!busy} onClick={() => open('restart')}>
                  <RotateCcw />
                  重启设备
                </button>
              )}
              <button disabled={!!busy} className="danger" onClick={() => open('force')}>
                <PowerOff />
                强制关机
              </button>
            </ActionMenu>
          )}
        </div>
      </div>
      <footer className="zoom">
        <button className="icon" aria-label="缩小" disabled={scale <= 0.1} onClick={() => adjust(1 / 1.2)}>
          <Minus />
        </button>
        <button
          className="zoom-text"
          data-hint={'恢复 100% · 按住 ' + modifier + ' 滚动缩放、拖动平移'}
          onClick={() => reset(1)}
        >
          {Math.round(scale * 100)}%
        </button>
        <button className="icon" aria-label="放大" disabled={scale >= 8} onClick={() => adjust(1.2)}>
          <Plus />
        </button>
        <i />
        <button className="icon" aria-label="适应窗口" aria-pressed={auto} onClick={() => reset(null)}>
          <Scan />
        </button>
        {skin && !prefs.raw && (
          <button
            className="icon"
            aria-label={shell ? '隐藏表壳' : '显示表壳'}
            aria-pressed={showSkin}
            onClick={() => {
              localStorage.setItem(skinKey, String(!showSkin))
              setShowSkin(!showSkin)
            }}
          >
            {shell ? <Watch /> : <Square />}
          </button>
        )}
      </footer>
    </main>
  )
}
