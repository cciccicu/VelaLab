import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from 'react'
import { invoke } from '@tauri-apps/api/core'
import { modified, modifier } from './platform'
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
  Search,
  X,
} from 'lucide-react'
import { Picker } from './Picker'
import { ActionMenu } from './ActionMenu'
import { guest, options, useLogFeed, type Entry, type Row, type Source } from './useLogFeed'
import './logs.css'

const selectionHint = modifier + ' 点选多条，Shift 连选，' + modifier + '+C 复制'

export type LogFilter = { source: 'quickapp' | 'system'; task: string }
type Props = {
  token: string
  instance: string
  active: boolean
  waiting: boolean
  disabled: boolean
  paused: boolean
  filter?: LogFilter
}

const levels = [
  { value: '', label: '全部级别' },
  { value: 'error', label: '仅错误' },
  { value: 'warn', label: '警告和错误' },
  { value: 'WARN', label: '仅警告' },
  { value: 'NOTICE', label: '通知' },
  { value: 'INFO', label: '信息' },
  { value: 'DEBUG', label: '调试' },
  { value: 'none', label: '无级别' },
]

function severity({ entry, text }: Row) {
  if (entry) return entry.error ? 'error' : (entry.level ?? 'none')
  if (/\b(?:error|fatal|panic|assertion failed|failed|fault|err)\b|错误|失败/i.test(text)) return 'error'
  const level = text.match(/\b(warn(?:ing)?|info|debug|notice)\b/i)?.[1].toUpperCase()
  return level === 'WARNING' ? 'WARN' : level ?? 'none'
}

function highlight(value: string, needle: string) {
  if (!needle) return value
  const lower = value.toLowerCase()
  const parts = []
  let offset = 0
  for (let i = lower.indexOf(needle); i !== -1; i = lower.indexOf(needle, offset)) {
    parts.push(value.slice(offset, i))
    offset = i + needle.length
    parts.push(<mark key={i}>{value.slice(i, offset)}</mark>)
  }
  if (!parts.length) return value
  parts.push(value.slice(offset))
  return parts
}

const LogRow = memo(function LogRow({
  row,
  copy,
  selected,
  needle,
  setTask,
  setTag,
}: {
  row: Row
  copy: (s: string) => void
  selected: boolean
  needle: string
  setTask: (v: string) => void
  setTag: (v: string) => void
}) {
  const e = row.entry
  if (row.marker) return <div className="log-break">{row.text}</div>
  if (!e)
    return (
      <div className="log-line" data-line={row.id} data-selected={selected} data-level={severity(row)}>
        {highlight(row.text || '\u00a0', needle)}
      </div>
    )
  const [line, ...rest] = e.message.split('\n')
  const extra = rest.join('\n')
  const reveal = !!needle && extra.toLowerCase().includes(needle)
  const level =
    e.error && !['ERROR', 'FATAL', 'ALERT', 'CRIT', 'EMERG'].includes(e.level ?? '')
      ? '异常'
      : (e.level ?? '—')
  const task = String(e.task)
  return (
    <div className="log-entry" data-line={row.id} data-selected={selected} data-level={severity(row)}>
      <div className="log-meta">
        <time title={e.time}>{highlight(e.time, needle)}</time>
        <b title={level === '异常' && e.level ? '固件级别 ' + e.level : undefined}>
          {highlight(level, needle)}
        </b>
        <button
          className="log-task"
          title={'筛选任务 ' + task + ' · ' + e.core}
          onClick={() => setTask(task)}
        >
          {highlight(e.core, needle)} · {highlight(task, needle)}
        </button>
        {e.tag && (
          <button className="log-tag" title={'筛选标签 ' + e.tag} onClick={() => setTag(e.tag!)}>
            {highlight(e.tag, needle)}
          </button>
        )}
      </div>
      <div className="log-message">
        {highlight(line, needle)}
        {rest.length > 0 && (
          <details key={String(reveal)} open={reveal}>
            <summary>
              {e.error ? '调用栈' : '展开全文'} · {rest.length} 行
            </summary>
            {highlight(extra, needle)}
          </details>
        )}
      </div>
      <button className="icon" aria-label="复制这条日志" onClick={() => copy(row.text)}>
        <Copy />
      </button>
    </div>
  )
})

export function LogViewer({ filter, ...props }: Props) {
  const initial = props.instance.startsWith('official/') ? 'official' : 'uart'
  const [source, setSource] = useState<Source>(initial)
  const [visited, setVisited] = useState<Source[]>([initial])
  function choose(next: Source) {
    setVisited((seen) => (seen.includes(next) ? seen : [...seen, next]))
    setSource(next)
  }
  useEffect(() => {
    if (filter) choose(filter.source)
  }, [filter])
  return visited.map((id) => (
    <div key={guest(id) ? props.token + '/' + id : id} hidden={source !== id} className="log-source">
      <LogStream
        {...props}
        active={props.active && source === id}
        filter={filter?.source === id ? filter : undefined}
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
  paused,
  filter,
  choose,
}: Props & { source: Source; choose: (s: Source) => void }) {
  const firmware = guest(source)
  const blocked = firmware && (waiting || disabled || paused)
  const feed = useLogFeed(source, token, instance, active && !blocked, waiting)
  const { rows, origin, error, loading, live, follow } = feed
  const [selected, setSelected] = useState(new Set<number>())
  const anchor = useRef<number | null>(null)
  const lead = useRef<number | null>(null)
  const [enabling, setEnabling] = useState(false)
  const [notice, setNotice] = useState('')
  const [task, setTask] = useState(filter?.task ?? '')
  const [tag, setTag] = useState('')
  const [level, setLevel] = useState('')
  const [more, setMore] = useState(false)
  const [query, setQuery] = useState('')
  // A null bookmark follows the tail. Otherwise count only new matching entries.
  const [bookmark, setBookmark] = useState<number | null>(null)
  const view = useRef<HTMLDivElement>(null)
  const needle = query.trim().toLowerCase()
  const label = tag.trim().toLowerCase()
  const filtered = !!(needle || task.trim() || label || level)
  const matching = useMemo(
    () =>
      rows.filter(
        ({ entry, text, marker }) =>
          !marker &&
          (!needle || text.toLowerCase().includes(needle)) &&
          (!entry ||
            ((!task.trim() || String(entry.task) === task.trim()) &&
              (!label || entry.tag?.toLowerCase().includes(label)))),
      ),
    [rows, needle, task, label],
  )
  const errors = useMemo(() => matching.filter((row) => severity(row) === 'error').length, [matching])
  const matches = useMemo(() => {
    if (!filtered) return rows
    if (!level) return matching
    return matching.filter(row => {
      const value = severity(row)
      return level === 'warn' ? value === 'error' || value === 'WARN' : value === level
    })
  }, [rows, filtered, matching, level])
  const records = useMemo(() => matches.filter((row) => !row.marker), [matches])
  const picked = useMemo(
    () => (selected.size ? records.filter((row) => selected.has(row.id)) : []),
    [records, selected],
  )
  const lastId = rows.at(-1)?.id ?? -1
  const unread = bookmark === null ? 0 : records.filter((row) => row.id > bookmark).length
  const textOf = (list: Row[]) => list.map((row) => row.text).join('\n')

  function unselect() {
    setSelected(new Set())
    anchor.current = lead.current = null
  }
  function resetFilters() {
    setTask('')
    setTag('')
    setLevel('')
    setQuery('')
  }
  useEffect(() => {
    if (!filter) return
    resetFilters()
    setTask(filter.task)
    setMore(false)
    unselect()
    setBookmark(null)
  }, [filter])
  useEffect(() => {
    unselect()
    setBookmark(null)
  }, [needle, task, label, level])

  function selectRow(id: number, append: boolean, range: boolean) {
    const next = new Set(append ? picked.map((row) => row.id) : [])
    const start = anchor.current
    if (range && start !== null && records.some((row) => row.id === start)) {
      for (const row of records) {
        if (row.id >= Math.min(id, start) && row.id <= Math.max(id, start)) next.add(row.id)
      }
    } else {
      anchor.current = id
      if (next.has(id)) next.delete(id)
      else next.add(id)
    }
    lead.current = id
    setSelected(next)
    setBookmark(lastId)
  }

  function move(key: string, range = false, wrap = false) {
    if (!records.length) return
    const index = records.findIndex((row) => row.id === lead.current)
    const end = records.length - 1
    const up = key === 'ArrowUp'
    const next = key === 'Home' ? 0 : key === 'End' ? end : index < 0 ? (up ? end : 0) : index + (up ? -1 : 1)
    const row = records[wrap ? (next + records.length) % records.length : Math.max(0, Math.min(end, next))]
    selectRow(row.id, false, range)
    view.current?.querySelector('[data-line="' + row.id + '"]')?.scrollIntoView({ block: 'nearest' })
  }

  useLayoutEffect(() => {
    const node = view.current
    if (active && bookmark === null && node) node.scrollTop = node.scrollHeight
  }, [active, bookmark, matches, more])

  function keyDown(e: KeyboardEvent) {
    if (e.target !== view.current) return
    if (e.key === 'Escape') unselect()
    if (['Home', 'End', 'ArrowUp', 'ArrowDown'].includes(e.key) && !modified(e)) {
      e.preventDefault()
      move(e.key, e.shiftKey)
    }
    if (!modified(e)) return
    if (e.key.toLowerCase() === 'c' && picked.length && window.getSelection()?.isCollapsed) {
      e.preventDefault()
      void copy(textOf(picked))
    }
    if (e.key.toLowerCase() === 'a') {
      e.preventDefault()
      window.getSelection()?.removeAllRanges()
      setSelected(new Set(records.map((row) => row.id)))
      setBookmark(lastId)
    }
  }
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
  async function save(output: string) {
    try {
      const path = await invoke<string | null>('export_log', { text: output })
      if (path) setNotice('已导出到 ' + path)
    } catch (e) {
      setNotice(String(e))
    }
  }

  const blockedReason = disabled
    ? '未启用设备端调试工具，可查看宿主机日志'
    : paused
      ? '设备已暂停，继续运行后可读取固件日志'
      : '等待固件启动…'
  const status = blocked
    ? paused
      ? '设备已暂停'
      : disabled
        ? '未启用调试工具'
        : '等待启动'
    : error
      ? '读取已停止'
      : loading
        ? '读取中…'
        : live
          ? follow
            ? '接收中'
            : '已暂停接收'
          : origin
  const count = records.length
  const conditions = [task.trim() && '任务 ' + task.trim(), tag.trim() && '标签 ' + tag.trim()]
    .filter(Boolean)
    .join(' · ')

  return (
    <div className="vl-logs">
      <header>
        {source === 'official' ? (
          <span>官方模拟器</span>
        ) : (
          <Picker label="日志来源" value={source} onChange={choose} options={options} />
        )}
        <Picker label="日志级别" value={level} onChange={setLevel} options={levels} />
        <div className="log-search">
          <label>
            <Search />
            <input
              data-search
              type="search"
              aria-label="搜索日志"
              placeholder="搜索日志…"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
                e.preventDefault()
                move(e.shiftKey ? 'ArrowUp' : 'ArrowDown', false, true)
              }}
            />
          </label>
          {!more && conditions && (
            <button
              className="log-conditions"
              data-hint={conditions + ' · 点击清除'}
              onClick={() => {
                setTask('')
                setTag('')
              }}
            >
              <span>{conditions}</span>
              <X />
            </button>
          )}
          {firmware && (
            <button
              className="icon"
              aria-label="筛选任务和标签"
              aria-pressed={more}
              onClick={() => setMore(!more)}
            >
              <Filter />
            </button>
          )}
        </div>
        <div className="log-actions">
          {source === 'navigation' && (
            <button
              className="icon"
              aria-label="启用页面事件"
              disabled={!live || blocked || enabling}
              onClick={enableEvents}
            >
              <Route />
            </button>
          )}
          {live && (
            <button
              className="icon"
              disabled={blocked || !!error}
              aria-label={follow ? '暂停接收' : '继续接收'}
              onClick={() => feed.setFollow(!follow)}
            >
              {follow ? <Pause /> : <Play />}
            </button>
          )}
          <button
            className="icon"
            disabled={blocked || loading}
            aria-label="重新读取最近记录"
            onClick={() => {
              unselect()
              setBookmark(null)
              feed.refresh()
            }}
          >
            <RefreshCw />
          </button>
          <button
            className="icon"
            aria-label="清空当前视图"
            disabled={!rows.length}
            onClick={() => {
              feed.clear()
              unselect()
              setBookmark(null)
            }}
          >
            <Eraser />
          </button>
          <ActionMenu title="日志操作" icon={<Ellipsis />}>
            {picked.length > 0 && (
              <button onClick={() => save(textOf(picked))}>
                <Download />
                导出选中的 {picked.length} 条…
              </button>
            )}
            <button disabled={!count} onClick={() => copy(textOf(matches))}>
              <Copy />
              复制筛选结果
            </button>
            <button disabled={!count} onClick={() => save(textOf(matches))}>
              <Download />
              导出筛选结果…
            </button>
            <button disabled={!filtered} onClick={resetFilters}>
              <X />
              清除全部筛选
            </button>
          </ActionMenu>
        </div>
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
            <button onClick={resetFilters} disabled={!filtered}>
              重置筛选
            </button>
          </div>
        )}
      </header>
      {error && !blocked && (
        <div className="log-error" role="alert">
          {error}
        </div>
      )}
      <div
        className="log-body"
        ref={view}
        tabIndex={0}
        aria-label={'日志列表，' + selectionHint}
        onScroll={({ currentTarget: el }) => {
          if (!active) return
          const atEnd = el.scrollHeight - el.scrollTop - el.clientHeight < 6
          setBookmark((old) => (atEnd ? null : (old ?? lastId)))
        }}
        onMouseDown={(e) => {
          if (e.shiftKey || modified(e)) {
            e.preventDefault()
            window.getSelection()?.removeAllRanges()
            view.current?.focus({ preventScroll: true })
          }
        }}
        onClick={(e) => {
          const target = e.target as Element
          if (target.closest('button, summary') || !window.getSelection()?.isCollapsed) return
          const row = target.closest<HTMLElement>('[data-line]')
          if (row) {
            view.current?.focus({ preventScroll: true })
            selectRow(Number(row.dataset.line), modified(e), e.shiftKey)
          } else unselect()
        }}
        onCopy={(e) => {
          if (!picked.length || !window.getSelection()?.isCollapsed) return
          e.preventDefault()
          e.clipboardData.setData('text/plain', textOf(picked))
          setNotice('已复制 ' + picked.length + ' 条')
        }}
        onKeyDown={keyDown}
      >
        {matches.map((row) => (
          <LogRow
            key={row.id}
            row={row}
            selected={selected.has(row.id)}
            copy={copy}
            needle={needle}
            setTask={setTask}
            setTag={setTag}
          />
        ))}
        {(!error || blocked) && !count && (
          <div className="log-empty">
            {blocked
              ? blockedReason
              : loading
                ? '正在读取…'
                : filtered
                  ? '没有匹配的记录'
                  : source === 'shell'
                    ? '打开 NSH 终端并执行命令，即可在这里查看 Shell 输出'
                  : live && follow
                    ? '等待新日志…'
                    : '暂无日志'}
            {!blocked && !loading && filtered && <button onClick={resetFilters}>清除全部筛选</button>}
          </div>
        )}
      </div>
      <footer>
        <span
          className="log-status"
          data-live={live && follow && !loading && !blocked && !error && !notice}
          title={notice || origin || status}
        >
          {notice || status}
        </span>
        {picked.length > 0 ? (
          <>
            <button onClick={() => copy(textOf(picked))} data-hint={selectionHint}>
              <Copy />
              复制 {picked.length} 条
            </button>
            <button className="icon" aria-label="取消选择" onClick={unselect}>
              <X />
            </button>
          </>
        ) : (
          <>
            {(errors > 0 || level === 'error') && (
              <button
                className="log-errors"
                aria-pressed={level === 'error'}
                aria-label="仅显示错误"
                onClick={() => setLevel(level === 'error' ? '' : 'error')}
              >
                {errors} 错误
              </button>
            )}
            <span title="当前显示的日志数">{count} 条</span>
          </>
        )}
        <button
          className="log-tail"
          aria-pressed={bookmark === null}
          onClick={() => setBookmark(bookmark === null ? lastId : null)}
        >
          <ArrowDownToLine />
          {bookmark === null ? '自动滚动' : unread ? unread + ' 条新日志' : '回到底部'}
        </button>
      </footer>
    </div>
  )
}
