import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  ArrowDownToLine,
  Copy,
  Download,
  Ellipsis,
  Eraser,
  Filter,
  Pause,
  Play,
  RefreshCw,
  Route,
  X,
} from 'lucide-react'
import { Picker } from './Picker'
import { ActionMenu } from './ActionMenu'
import './logs.css'

const sources = {
  quickapp: '快应用',
  navigation: '页面导航',
  system: '系统',
  qemu: '模拟器',
  companion: '蓝牙伴侣',
  uart: '串口记录',
}
type Source = keyof typeof sources
type Guest = 'quickapp' | 'navigation' | 'system'
const guest = (s: Source): s is Guest => s === 'quickapp' || s === 'navigation' || s === 'system'
const options = (Object.keys(sources) as Source[]).map((value) => ({
  value,
  label: sources[value],
  group: guest(value) ? '固件' : '宿主机',
}))
type Entry = {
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
type Row = { id: number; text: string; entry?: Entry; marker?: boolean }
type Props = {
  token: string
  instance: string
  active: boolean
  waiting: boolean
  disabled: boolean
  filter?: { task: string }
}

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

const LogRow = memo(function LogRow({
  row,
  copy,
  selected,
}: {
  row: Row
  copy: (s: string) => void
  selected: boolean
}) {
  const e = row.entry
  if (row.marker) return <div className="log-break">{row.text}</div>
  if (!e)
    return (
      <div className="log-line" data-line={row.id} data-selected={selected}>
        {row.text || '\u00a0'}
      </div>
    )
  const [line, ...rest] = e.message.split('\n')
  return (
    <div className="log-entry" data-line={row.id} data-selected={selected} data-error={e.error}>
      <div className="log-meta">
        <time>{e.time}</time>
        <b>{e.level ?? (e.error ? '异常' : '—')}</b>
        <span>{e.tag}</span>
        <span>
          {e.core} · {e.task}
        </span>
        <button className="icon" aria-label="复制这条日志" onClick={() => copy(row.text)}>
          <Copy />
        </button>
      </div>
      <div className="log-message">
        {line}
        {rest.length > 0 && (
          <details>
            <summary>
              {e.error ? '调用栈' : '展开全文'} · {rest.length} 行
            </summary>
            {rest.join('\n')}
          </details>
        )}
      </div>
    </div>
  )
})

export function LogViewer({ filter, ...props }: Props) {
  const initial = props.instance.startsWith('official/') ? 'qemu' : 'quickapp'
  const [source, setSource] = useState<Source>(initial)
  const [visited, setVisited] = useState<Source[]>([initial])
  function choose(next: Source) {
    if (!visited.includes(next)) setVisited([...visited, next])
    setSource(next)
  }
  useEffect(() => {
    if (filter) choose('quickapp')
  }, [filter])
  return visited.map((id) => (
    <div key={props.token + '/' + id} hidden={source !== id} className="log-source">
      <LogStream
        {...props}
        active={props.active && source === id}
        filter={id === 'quickapp' ? filter : undefined}
        source={id}
        choose={choose}
      />
    </div>
  ))
}

function LogStream({
  token,
  instance,
  source,
  active,
  waiting,
  disabled,
  filter,
  choose,
}: Props & {
  source: Source
  choose: (s: Source) => void
}) {
  const [rows, setRows] = useState<Row[]>([])
  const [selected, setSelected] = useState(new Set<number>())
  const anchor = useRef<number | null>(null)
  const [origin, setOrigin] = useState('')
  const [error, setError] = useState('')
  const [enabling, setEnabling] = useState(false)
  const [notice, setNotice] = useState('')
  const [refresh, reload] = useState(0)
  const [follow, setFollow] = useState(true)
  const [task, setTask] = useState(filter?.task ?? '')
  const [tag, setTag] = useState('')
  const [level, setLevel] = useState('')
  const [more, setMore] = useState(false)
  const [query, setQuery] = useState('')
  const [bottom, setBottom] = useState(true)
  const view = useRef<HTMLDivElement>(null)
  const cursor = useRef<object | null>(null)
  const sequence = useRef(0)
  const hostRefresh = useRef<number | undefined>(undefined)
  const sdk = instance.startsWith('official/')
  const sdkCursor = useRef<number | undefined>(undefined)
  const live = (sdk || guest(source)) && !!token
  const pending = guest(source) && (waiting || disabled)
  const canFollow = live && !pending

  useEffect(() => {
    if (!filter) return
    unselect()
    setBottom(true)
    setTask(filter.task)
    setMore(false)
    setTag('')
    setLevel('')
    setQuery('')
  }, [filter])

  useEffect(() => {
    if (!active || pending) return
    let stopped = false
    let timer: number
    async function read() {
      try {
        if (sdk) {
          if (!token || (!follow && sdkCursor.current != null && hostRefresh.current === refresh)) return
          const batch = await invoke<{ cursor: number; entries: { source: string; text: string }[] }>(
            'official_action', { token, request: { action: 'logs', arg: { cursor: sdkCursor.current, limit: 500 } } },
          )
          if (stopped) return
          sdkCursor.current = batch.cursor
          hostRefresh.current = refresh
          const lines = batch.entries.map((e) => ({ text: '[' + e.source + '] ' + e.text, id: sequence.current++ }))
          if (lines.length) setRows((prev) => [...prev, ...lines].slice(-5000))
          if (follow) timer = window.setTimeout(read, 500)
        } else if (!guest(source)) {
          if (hostRefresh.current === refresh) return
          const logs = await invoke<Host>('host_logs', { instance })
          if (stopped) return
          hostRefresh.current = refresh
          setOrigin((logs.running ? '本次运行' : '上次运行') + ' · ' + logs.path)
          const text = logs[source].replace(/\r?\n$/, '')
          setRows(text ? text.split(/\r?\n/).map((text, id) => ({ text, id })) : [])
          setSelected(new Set())
          anchor.current = null
        } else {
          if (cursor.current && !follow) return
          const batch = await invoke<Batch>('read_log', { instance, token, source, cursor: cursor.current })
          if (stopped) return
          setOrigin((batch.live ? '当前设备' : '固件存档') + ' · ' + batch.path)
          const start = sequence.current
          sequence.current += batch.entries.length + 2
          const first = !cursor.current
          if (batch.entries.length || first || batch.gap || batch.truncated)
            setRows((prev) => append(first ? [] : prev, batch, start))
          cursor.current = batch.cursor
          if (follow && batch.cursor) timer = window.setTimeout(read, 500)
        }
        setError('')
      } catch (e) {
        if (!stopped) setError(String(e))
      }
    }
    void read()
    return () => {
      stopped = true
      clearTimeout(timer)
    }
  }, [active, instance, token, source, pending, follow, refresh, sdk])

  const matches = useMemo(() => {
    const keyword = query.trim().toLowerCase()
    const label = tag.trim().toLowerCase()
    return rows.filter(({ entry: e, text }) =>
      !e
        ? !keyword || text.toLowerCase().includes(keyword)
        : (!task.trim() || String(e.task) === task.trim()) &&
          (!label || e.tag?.toLowerCase().includes(label)) &&
          (!level ||
            (level === 'error'
              ? e.error
              : level === 'warn'
                ? e.level?.startsWith('WARN')
                : e.level === level)) &&
          (!keyword || text.toLowerCase().includes(keyword)),
    )
  }, [rows, query, task, tag, level])
  const output = useMemo(() => matches.map((row) => row.text).join('\n'), [matches])
  const picked = useMemo(() => matches.filter((row) => selected.has(row.id)), [matches, selected])
  const selection = () => picked.map((row) => row.text).join('\n')
  function unselect() {
    setSelected(new Set())
    anchor.current = null
  }
  useEffect(unselect, [query, task, tag, level, refresh])
  function selectRow(id: number, append: boolean, range: boolean) {
    const next = new Set(append ? picked.map((row) => row.id) : [])
    const start = anchor.current
    if (range && start !== null && matches.some((row) => row.id === start)) {
      for (const row of matches) {
        if (!row.marker && row.id >= Math.min(id, start) && row.id <= Math.max(id, start)) next.add(row.id)
      }
    } else {
      anchor.current = id
      if (next.has(id)) next.delete(id)
      else next.add(id)
    }
    setSelected(next)
    setBottom(false)
  }

  useLayoutEffect(() => {
    const node = view.current
    if (active && bottom && node) node.scrollTop = node.scrollHeight
  }, [active, bottom, output])
  useEffect(() => {
    if (!notice) return
    const timer = setTimeout(() => setNotice(''), 3000)
    return () => clearTimeout(timer)
  }, [notice])

  const copy = useCallback(async (text: string) => {
    try {
      await navigator.clipboard.writeText(text)
      setNotice('已复制')
    } catch (e) {
      setNotice(String(e))
    }
  }, [])
  async function enableEvents() {
    setEnabling(true)
    try {
      const supported = await invoke<boolean>('resource_action', { token, request: { op: 'events' } })
      setNotice(supported ? '已启用页面事件' : '当前固件不支持页面事件开关')
    } catch (e) {
      setNotice(String(e))
    } finally {
      setEnabling(false)
    }
  }
  async function save() {
    try {
      const path = await invoke<string | null>('export_log', { text: output })
      if (path) setNotice('已导出到 ' + path)
    } catch (e) {
      setNotice(String(e))
    }
  }
  const filters = [task.trim() && '任务 ' + task, tag.trim() && '标签 ' + tag].filter(Boolean).join(' · ')
  function clearFilters() {
    setTask('')
    setTag('')
  }

  const count = matches.filter((row) => !row.marker).length
  return (
    <div className="vl-logs">
      <header>
        {sdk ? <span>官方模拟器</span> : <Picker label="日志来源" value={source} onChange={choose} options={options} />}
        {guest(source) && (
          <Picker
            label="日志级别"
            value={level}
            onChange={setLevel}
            options={[
              { value: '', label: '全部级别' },
              { value: 'error', label: '仅错误' },
              { value: 'warn', label: '警告' },
              { value: 'INFO', label: 'INFO' },
              { value: 'DEBUG', label: 'DEBUG' },
              { value: 'LOG', label: 'LOG' },
            ]}
          />
        )}
        <div className="log-search">
          <input
            data-search
            type="search"
            aria-label="搜索日志"
            placeholder="搜索日志…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          {guest(source) && (
            <button
              className="icon"
              aria-label="筛选任务和标签"
              aria-pressed={more}
              onClick={() => setMore(!more)}
            >
              <Filter />
            </button>
          )}
          {!more && filters && (
            <button className="log-conditions" data-hint={filters + ' · 点击清除'} onClick={clearFilters}>
              <span>{filters}</span>
              <X />
            </button>
          )}
          {more && (
            <div className="log-filter">
              <input
                type="search"
                placeholder="任务 ID"
                aria-label="任务 ID"
                value={task}
                onChange={(e) => setTask(e.target.value)}
              />
              <input
                type="search"
                placeholder="标签"
                aria-label="标签"
                value={tag}
                onChange={(e) => setTag(e.target.value)}
              />
              <button onClick={clearFilters}>重置</button>
            </div>
          )}
        </div>
        {source === 'navigation' && (
          <button className="icon" aria-label="启用页面事件" disabled={!canFollow || enabling} onClick={enableEvents}>
            <Route />
          </button>
        )}
        {canFollow && !error && (
          <button
            className="icon"
            aria-label={follow ? '暂停接收' : '继续接收'}
            onClick={() => setFollow(!follow)}
          >
            {follow ? <Pause /> : <Play />}
          </button>
        )}
        <button
          className="icon"
          disabled={pending}
          aria-label="重新读取最近记录"
          onClick={() => {
            cursor.current = null
            setBottom(true)
            reload((n) => n + 1)
          }}
        >
          <RefreshCw />
        </button>
        <button
          className="icon"
          aria-label="清空当前视图"
          onClick={() => {
            setRows([])
            unselect()
            setBottom(true)
          }}
        >
          <Eraser />
        </button>
        <ActionMenu title="复制与导出" icon={<Ellipsis />} disabled={!output}>
          <button onClick={() => copy(output)}>
            <Copy />
            复制筛选结果
          </button>
          <button onClick={save}>
            <Download />
            导出筛选结果…
          </button>
        </ActionMenu>
      </header>
      {error && <div className="log-error">{error}</div>}
      <div
        className="log-body"
        ref={view}
        tabIndex={0}
        aria-label="日志列表，Ctrl 点选多条，Shift 连选，Ctrl+C 复制"
        onScroll={({ currentTarget: el }) => {
          setBottom(el.scrollHeight - el.scrollTop - el.clientHeight < 6)
        }}
        onMouseDown={(e) => {
          if (e.shiftKey || e.ctrlKey) {
            e.preventDefault()
            window.getSelection()?.removeAllRanges()
            view.current?.focus({ preventScroll: true })
          }
        }}
        onClick={(e) => {
          const target = e.target as Element
          if (target.closest('button, summary') || !window.getSelection()?.isCollapsed) return
          const row = target.closest<HTMLElement>('[data-line]')
          if (row) selectRow(Number(row.dataset.line), e.ctrlKey || e.metaKey, e.shiftKey)
          else unselect()
        }}
        onCopy={(e) => {
          if (!picked.length || !window.getSelection()?.isCollapsed) return
          e.preventDefault()
          e.clipboardData.setData('text/plain', selection())
          setNotice('已复制 ' + picked.length + ' 条')
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape') unselect()
          if (
            e.ctrlKey &&
            e.key.toLowerCase() === 'c' &&
            picked.length &&
            window.getSelection()?.isCollapsed
          ) {
            e.preventDefault()
            void copy(selection())
          }
          if (e.ctrlKey && e.key.toLowerCase() === 'a') {
            e.preventDefault()
            window.getSelection()?.removeAllRanges()
            setSelected(new Set(matches.filter((row) => !row.marker).map((row) => row.id)))
            setBottom(false)
          }
        }}
      >
        {matches.map((row) => (
          <LogRow key={row.id} row={row} selected={selected.has(row.id)} copy={copy} />
        ))}
        {!error && !count && (
          <p>
            {pending
              ? disabled
                ? '未启用设备端调试工具，可查看宿主机日志'
                : '等待固件启动…'
              : origin
                ? '没有匹配的记录'
                : '正在读取…'}
          </p>
        )}
      </div>
      <footer>
        <span title={notice || origin}>
          {notice || (canFollow && !error ? (follow ? '实时跟随' : '已暂停接收') : origin)}
        </span>
        {picked.length ? (
          <>
            <button onClick={() => copy(selection())} data-hint="Ctrl 点选多条，Shift 连选，Ctrl+C 复制">
              <Copy />
              复制 {picked.length} 条
            </button>
            <button className="icon" aria-label="取消选择" onClick={unselect}>
              <X />
            </button>
          </>
        ) : (
          <span>{count} 条</span>
        )}
        <button className={bottom ? 'chosen' : ''} aria-pressed={bottom} onClick={() => setBottom(!bottom)}>
          <ArrowDownToLine />
          {bottom ? '自动滚动' : '回到底部'}
        </button>
      </footer>
    </div>
  )
}
