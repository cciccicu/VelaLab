import { readHardware, batteryLabel, type Reading } from './sensors'
import { useCallback, useEffect, useRef, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import { modelLabel, type Catalogue, type Device, type Status } from './api'

type Update = { status?: Status; error?: string }
export type Notice = { text: string; bad: boolean; action?: { label: string; onClick: () => void } }
export type Binding = { device: Device; key: string }
export type FrameSink = { last?: ArrayBuffer; draw?: (data: ArrayBuffer) => void }

export function useDevice(hardwareVisible: boolean) {
  const [catalogue, setCatalogue] = useState<Catalogue>({
    items: [], models: [], issues: [], initial: null, officialSupported: false,
  })
  const [selection, setSelection] = useState<Binding>()
  const [loaded, setLoaded] = useState(false)
  const [busy, setBusy] = useState('')
  const [binding, setBinding] = useState(false)
  const [status, setStatus] = useState<Status>()
  const [token, setToken] = useState('')
  const [notice, setNotice] = useState<Notice>()
  const [readings, setReadings] = useState<Reading[]>([])
  const [hardwareError, setHardwareError] = useState('')
  const sample = useRef(0)
  const frame = useRef<FrameSink>({})
  const [frameError, setFrameError] = useState('')
  const [frameAttempt, setFrameAttempt] = useState(0)
  const fail = useCallback((e: unknown) => setNotice({ bad: true, text: String(e) }), [])
  const tell = useCallback((text: string, action?: Notice['action']) => setNotice({ bad: false, text, action }), [])
  const current = selection?.device
  const instance = current?.instance || ''
  const running = status?.running ?? !!current?.pid
  const model = catalogue.models.find((m) => m.id === current?.model)

  const select = useCallback((device?: Device, sameInstance = false) => {
    setNotice(undefined)
    if (sameInstance && device) {
      setStatus((prev) =>
        prev ? { ...prev, running: Boolean(device.pid), pid: device.pid } : undefined,
      )
    } else {
      setStatus(undefined)
    }
    setToken('')
    setBinding(Boolean(device?.pid))
    sample.current++
    setReadings([])
    setHardwareError('')
    frame.current = {}
    setFrameError('')
    setSelection(device && { device, key: crypto.randomUUID() })
  }, [])

  async function refresh(requested = instance, force = false) {
    const list = await invoke<Catalogue>('catalogue')
    for (const model of list.models) model.name = modelLabel(model.name, model.id)
    for (const item of list.items) item.model_name = modelLabel(item.model_name, item.model)
    const initial = loaded ? null : list.initial
    let target = list.items.find((d) => d.instance === (initial ?? requested))
    if (initial === null) target ??= list.items.find((d) => d.pid) ?? list.items[0]
    else if (!target) list.issues.unshift(initial ? '未找到指定设备 ' + initial : '--instance 缺少实例标识')
    setCatalogue(list)
    // Reopen stopped devices on refresh. A newly created device may reuse the same key.
    if (force || !target?.pid || target.instance !== instance || target.pid !== current?.pid) {
      select(target, target?.instance === instance)
    }
    if (list.issues.length) fail(list.issues.join(' · '))
  }
  useEffect(() => {
    void refresh()
      .catch(fail)
      .finally(() => setLoaded(true))
  }, [])

  useEffect(() => {
    let live = true
    const updates = new Channel<Update>()
    const key = selection?.key || ''
    let sessionId: string | null | undefined
    let ended = false
    updates.onmessage = ({ status: next, error }) => {
      if (!live) return
      if (next) {
        if (sessionId === undefined) sessionId = next.session
        if (!next.running || next.session !== sessionId) {
          ended = true
          setToken('')
          sample.current++
          setReadings([])
          setHardwareError('')
        }
        setStatus(next)
        setCatalogue((list) => {
          const item = list.items.find((d) => d.instance === instance)
          if (!item || item.pid === next.pid) return list
          return { ...list, items: list.items.map((d) => d === item ? { ...d, pid: next.pid } : d) }
        })
      }
      if (error) fail(error)
    }
    if (selection || loaded) {
      if (selection?.device.pid) setBinding(true)
      void invoke<boolean>('bind', { instance, token: key, running: !!current?.pid, updates })
        .then((connected) => {
          if (live && connected && !ended) setToken(key)
        })
        .catch((e) => {
          if (live) fail(e)
        })
        .finally(() => {
          if (live) setBinding(false)
        })
    } else {
      setBinding(false)
    }
    return () => {
      live = false
    }
  }, [selection])

  const waitForSdk = !!current?.official && status?.boot?.state !== 'ready'
  useEffect(() => {
    if (!token || waitForSdk) return
    let live = true
    let first = true
    const sink = frame.current
    const frames = new Channel<ArrayBuffer>()
    const errors = new Channel<string>()
    const onError = (error: unknown) => {
      if (live) setFrameError(String(error))
    }
    errors.onmessage = onError
    frames.onmessage = (data) => {
      if (!live) return
      if (first) {
        first = false
        setFrameError('')
      }
      sink.last = data
      sink.draw?.(data)
    }
    void invoke('watch_frames', { token, frames, errors }).catch(onError)
    return () => {
      live = false
    }
  }, [token, frameAttempt, waitForSdk])

  const refreshHardware = useCallback(async () => {
    const id = ++sample.current
    try {
      const rows = await readHardware(token)
      if (id === sample.current) {
        setReadings(rows)
        setHardwareError('')
      }
      return rows
    } catch (e) {
      if (id === sample.current) setHardwareError(String(e))
      throw e
    }
  }, [token])

  useEffect(() => {
    if (!token || current?.official || status?.paused) return
    let live = true
    let timer: number
    async function poll() {
      // Read once for the status bar and hardware panel. Errors are shown in both.
      await refreshHardware().catch(() => undefined)
      if (live) timer = window.setTimeout(poll, hardwareVisible ? 1500 : 5000)
    }
    void poll()
    return () => {
      live = false
      clearTimeout(timer)
      sample.current++
    }
  }, [token, current?.official, status?.paused, hardwareVisible, refreshHardware])

  useEffect(() => {
    if (!notice || notice.bad) return
    const timer = setTimeout(() => setNotice(undefined), notice.action ? 9000 : 4200)
    return () => clearTimeout(timer)
  }, [notice])
  async function power(action: string, batteryLevel?: number) {
    setBusy(action)
    setNotice(undefined)
    try {
      if (action !== 'connect') {
        try {
          await invoke('power', { instance, action, batteryLevel })
        } catch (e) {
          // A battery write can fail after the old session has already ended.
          if (batteryLevel != null) await refresh(instance, true)
          throw e
        }
      }
      await refresh(instance, true)
      if (current?.official && action === 'start')
        tell('官方模拟器已启动。如果屏幕为空，请在「应用与资源」中启动快应用。')
      if (batteryLevel != null) tell('已在启动时写入模拟电量 ' + batteryLevel + '%')
    } catch (e) {
      fail(e)
    } finally {
      setBusy('')
    }
  }
  const operate = (action: string, raw = false, screenshotDir?: string, durationMs?: number) => {
    const sink = frame.current
    void invoke<string>('operate', { token, action, raw, screenshotDir, durationMs })
      .then((path) => {
        if (path && sink === frame.current) tell('截图已保存到 ' + path)
      })
      .catch((e) => {
        if (sink === frame.current) fail(e)
      })
  }
  return {
    catalogue,
    current,
    instance,
    running,
    status,
    token,
    model,
    loaded,
    busy,
    binding,
    battery: !current?.official && token && (hardwareError ? '读取失败' : batteryLabel(readings)),
    readings,
    hardwareError,
    refreshHardware,
    notice,
    setNotice,
    fail,
    tell,
    refresh,
    select,
    power,
    operate,
    frame: frame.current,
    frameError,
    reconnectFrames: () => setFrameAttempt((n) => n + 1),
    key: selection?.key || '',
  }
}
export type Controller = ReturnType<typeof useDevice>
