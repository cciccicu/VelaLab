import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'

export const sources = {
  quickapp: '快应用',
  navigation: '页面导航',
  system: '系统',
  qemu: '模拟器',
  companion: '蓝牙伴侣',
  uart: '串口记录',
}
export type Source = keyof typeof sources | 'official'
export type Guest = 'quickapp' | 'navigation' | 'system'
export const guest = (s: Source): s is Guest => s === 'quickapp' || s === 'navigation' || s === 'system'
export const options = (Object.keys(sources) as (keyof typeof sources)[]).map((value) => ({
  value,
  label: sources[value],
  group: guest(value) ? '固件' : '宿主机',
}))
export type Entry = {
  time: string
  task: number
  core: string
  level: string | null
  tag: string | null
  message: string
  error: boolean
}
type Batch = {
  path: string
  entries: Entry[]
  cursor: object | null
  live: boolean
  gap: boolean
  truncated: boolean
}
type Host = { path: string; running: boolean; qemu: string; companion: string; uart: string }
export type Row = { id: number; text: string; entry?: Entry; marker?: boolean }

type SdkBatch = { cursor: number; missed: number; entries: { source: string; text: string }[] }
type Position = number | object | null

function format(e: Entry) {
  return (
    [e.time, e.task, e.level, e.core, e.tag]
      .filter((v) => v != null)
      .map((v) => '[' + v + '] ')
      .join('') + e.message
  )
}

function append(previous: Row[], batch: Batch, start: number): Row[] {
  const rows = previous.slice()
  const last = previous.at(-1)?.entry
  const first = batch.entries[0]
  if (batch.gap)
    rows.push({ id: start++, marker: true, text: '无法确认日志续读位置，部分记录可能重复或缺失' })
  if (batch.truncated) rows.push({ id: start++, marker: true, text: '较早的记录已截断' })
  // The cursor can replay the last record with a newly arrived stack trace.
  if (
    last &&
    first &&
    !batch.gap &&
    !batch.truncated &&
    first.time === last.time &&
    first.task === last.task &&
    first.core === last.core &&
    first.level === last.level &&
    first.tag === last.tag &&
    first.message.startsWith(last.message + '\n')
  ) {
    rows[rows.length - 1] = { id: rows[rows.length - 1].id, text: format(first), entry: first }
  }
  for (const entry of batch.entries) {
    if (rows.at(-1)?.entry !== entry) rows.push({ id: start++, text: format(entry), entry })
  }
  return rows.slice(-1500)
}

// A refresh replaces the visible history. A resume continues at the last
// accepted cursor, including when the tab has been hidden for a while.
async function readPage(source: Source, token: string, instance: string, cursor: Position, start: number) {
  if (source === 'official') {
    const batch = await invoke<SdkBatch>('official_action', {
      token,
      request: { action: 'logs', arg: { cursor, limit: 500 } },
    })
    const rows: Row[] = []
    if (batch.missed) rows.push({ id: start++, marker: true, text: '已错过 ' + batch.missed + ' 条日志' })
    for (const entry of batch.entries) {
      rows.push({ id: start++, text: '[' + entry.source + '] ' + entry.text })
    }
    return {
      origin: '官方模拟器 · 本次运行',
      cursor: batch.cursor,
      length: rows.length,
      apply: (prev: Row[]) => [...prev, ...rows].slice(-5000),
    }
  }
  if (guest(source)) {
    const batch = await invoke<Batch>('read_log', { instance, token, source, cursor })
    return {
      origin: (batch.live ? '当前设备' : '固件存档') + ' · ' + batch.path,
      cursor: batch.cursor,
      length: batch.entries.length + Number(batch.gap) + Number(batch.truncated),
      apply: (prev: Row[]) => append(prev, batch, start),
    }
  }
  const logs = await invoke<Host>('host_logs', { instance })
  const text = logs[source].replace(/\r?\n$/, '')
  const rows = text ? text.split(/\r?\n/).map((text, index) => ({ text, id: start + index })) : []
  return {
    origin: (logs.running ? '本次运行' : '上次运行') + ' · ' + logs.path,
    cursor: null,
    length: rows.length,
    apply: () => rows,
  }
}

export function useLogFeed(source: Source, token: string, instance: string, active: boolean) {
  const [rows, setRows] = useState<Row[]>([])
  const [origin, setOrigin] = useState('')
  const [error, setError] = useState('')
  const [follow, setFollow] = useState(true)
  const [revision, setRevision] = useState(0)
  const [loading, setLoading] = useState(true)
  const nextId = useRef(0)
  // An absent position means the first read is due. A null cursor means a snapshot.
  const position = useRef<Position | undefined>(undefined)
  const live = !!token && (guest(source) || source === 'official')

  useEffect(() => {
    if (!active || error || (position.current !== undefined && (!follow || position.current === null))) return
    let stopped = false
    let timer: number
    async function read() {
      const initial = position.current === undefined
      try {
        const page = await readPage(source, token, instance, position.current ?? null, nextId.current)
        if (stopped) return
        position.current = page.cursor
        nextId.current += page.length
        if (initial || page.length) setRows((prev) => page.apply(initial ? [] : prev))
        setOrigin(page.origin)
        setLoading(false)
        if (follow && page.cursor !== null) {
          const delay = document.hidden ? 4000 : page.length ? 1000 : 2000
          timer = window.setTimeout(read, delay)
        }
      } catch (e) {
        if (stopped) return
        setLoading(false)
        setError(String(e))
      }
    }
    void read()
    return () => {
      stopped = true
      clearTimeout(timer)
    }
  }, [active, instance, token, source, follow, revision, error])

  function refresh() {
    position.current = undefined
    setError('')
    setLoading(true)
    setRevision((v) => v + 1)
  }
  return { rows, origin, error, loading, live, follow, setFollow, refresh, clear: () => setRows([]) }
}
