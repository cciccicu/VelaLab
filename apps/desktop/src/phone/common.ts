import { useEffect, useRef, useState } from 'react'

export type Request = <T>(op: string, args?: object) => Promise<T>
export type Cursor = { session: string; sequence: number }
export type Queued = { before: Cursor; link: number }
export type City = { name: string; location_key: string }
export type App = {
  id: string
  name: string
  hidden: boolean | null
  persist: boolean | null
  in_more: boolean | null
  can_more: boolean | null
}

type Time = { hour: number; minute: number }
type Conditions = { auto_screen: number; only_lockscreen: number; only_wear: number | null }
type Reading =
  | { Battery: { percent: number; charging: number | null } }
  | { Status: { battery: number | null; charging: boolean; wearing: boolean; sleeping: boolean } }
  | { Changed: { charging: number | null; wearing: number | null; sleeping: number | null } }
  | { Wearing: number }
  | { Storage: { used: number; total: number } }
  | {
      Preferences: {
        notification: Conditions | null
        sync_dnd: boolean | null
        wear_mode: number | null
        disconnect_alert: boolean | null
      }
    }
  | { Timing: { mode: number; start: Time | null; end: Time | null; repeat_days: number | null } }
  | { AppLayout: { layout: number; supported: number | null } }
  | { Vibration: { kind: number; id: number; builtins: number | null }[] }
  | { AppOrder: App[] }
  | { Sports: { items: { kind: number; show: boolean }[]; shortcut: number | null } }
  | { ListTooLong: { count: number } }

export type Reply =
  | 'Empty'
  | 'Data'
  | { System: Reading }
  | { ErrorCode: number }
  | { WeatherConfig: { unit: number | null; alerts: number | null } }
  | { Cities: City[] }
export type PhoneEvent = {
  cursor: Cursor
  time: string
  link: number
  command: number
  service: 'System' | 'Weather' | 'Notification'
  reply: Reply
}
type Batch = { events: PhoneEvent[]; cursor: Cursor; missed: number }

export type Panel = {
  disabled: boolean
  events: PhoneEvent[]
  queue: (label: string, op: string, args?: object) => Promise<Queued | undefined>
}

// Events use a run-wide cursor, independent of Interconnect and of the active link.
export function useEvents(active: boolean, request: Request) {
  const cursor = useRef<Cursor | null>(null)
  const [events, setEvents] = useState<PhoneEvent[]>([])
  const [missed, setMissed] = useState(0)
  const [error, setError] = useState('')

  useEffect(() => {
    if (!active || error) return
    let closed = false
    let timer: number
    async function read() {
      try {
        const batch = await request<Batch>('events', { cursor: cursor.current })
        if (closed) return
        cursor.current = batch.cursor
        if (batch.missed) setMissed((n) => n + batch.missed)
        if (batch.events.length) setEvents((rows) => rows.concat(batch.events).slice(-128))
        timer = window.setTimeout(read, 1000)
      } catch (e) {
        if (!closed) setError(String(e))
      }
    }
    void read()
    return () => {
      closed = true
      clearTimeout(timer)
    }
  }, [active, request, error])

  return { events, missed, error, resume: () => setError('') }
}

export function clock(time: string) {
  return new Date(time).toLocaleTimeString('zh-CN', { hour12: false })
}

// Weather uses local calendar dates. Preserve the offset when encoding timestamps.
export function timestamp(value: string) {
  const date = value ? new Date(value) : new Date()
  const offset = -date.getTimezoneOffset()
  const pad = (n: number) => String(Math.abs(n)).padStart(2, '0')
  const local = new Date(date.getTime() + offset * 60000).toISOString().slice(0, 19)
  return local + (offset < 0 ? '-' : '+') + pad(Math.trunc(offset / 60)) + ':' + pad(offset % 60)
}
