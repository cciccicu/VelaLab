import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { invoke } from '@tauri-apps/api/core'
import type { Box as Bounds, Point } from './api'
import {
  Box,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Crosshair,
  Copy,
  Check,
  FoldVertical,
  Image,
  Pause,
  Play,
  RefreshCw,
  Search,
  Timer,
  Type,
  UnfoldVertical,
  X,
} from 'lucide-react'
import './inspector.css'

interface Props {
  token: string
  active: boolean
  pick: Point | null
  onMark: (rect: Bounds | null) => void
}
interface Widget {
  id: number
  parent: number | null
  kind: string
  text: string | null
  bounds: Bounds
  unclipped_bounds: Bounds | null
  properties: string[]
  visible: boolean | null
}
interface Page {
  revision: string
  layer: 'active' | 'top' | 'system'
  nodes: Widget[]
}
interface Row extends Widget {
  path: string
  depth: number
  children: number
}
const labels: Record<string, string> = {
  clickable: '可点击',
  click_focusable: '点击聚焦',
  checkable: '可勾选',
  scrollable: '可滚动',
  press_lock: '按压锁定',
  event_bubble: '事件冒泡',
  gesture_bubble: '手势冒泡',
  advanced_hit_test: '自定义命中',
  floating: '浮动',
  overflow_visible: '允许溢出',
  checked: '已勾选',
  focused: '已聚焦',
  focus_key: '按键聚焦',
  edited: '编辑中',
  hovered: '悬停',
  pressed: '按下',
  scrolled: '滚动中',
  disabled: '已禁用',
}
const layers = { active: '当前页面', top: '顶层', system: '系统层' }

// IDs belong to one observation only. Preserve expansion by tree position and kind.
function indexPage(page: Page) {
  const byId = new Map<number, Row>()
  let roots = 0
  const rows = page.nodes.map((widget) => {
    const parent = widget.parent == null ? null : byId.get(widget.parent)
    const index = parent ? parent.children++ : roots++
    const path = (parent?.path ?? '') + '/' + index + ':' + widget.kind
    const row = { ...widget, path, depth: parent ? parent.depth + 1 : 0, children: 0 }
    byId.set(widget.id, row)
    return row
  })
  return { rows, byId, revision: page.revision, layer: layers[page.layer] }
}
type Tree = ReturnType<typeof indexPage>

function hitTest(tree: Tree, { x, y }: Point) {
  let best: Row | undefined
  for (const row of tree.rows) {
    const [l, t, r, b] = row.bounds
    if (row.visible !== false && x >= l && x <= r && y >= t && y <= b && (!best || row.depth >= best.depth))
      best = row
  }
  return best
}

function displayKind(row: Row) {
  if (row.kind === 'other') return row.children ? '容器' : '控件'
  return (
    (
      {
        object: '对象',
        span: '文本段',
        label: '文字',
        img: '图片',
        image: '图片',
        btn: '按钮',
        button: '按钮',
      } as Record<string, string>
    )[row.kind] ?? row.kind
  )
}

function size([l, t, r, b]: Bounds) {
  return r - l + 1 + ' × ' + (b - t + 1)
}
function widgetText({ path, depth, children, ...widget }: Row) {
  return JSON.stringify(widget, null, 2)
}

function Details({ row, parent, goTo, close }: {
  row: Row
  parent?: Row
  goTo: (row: Row) => void
  close: () => void
}) {
  const [copied, setCopied] = useState('')
  const [error, setError] = useState('')
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(''), 1400)
    return () => clearTimeout(timer)
  }, [copied])
  async function copy(label: string, text: string) {
    try {
      await navigator.clipboard.writeText(text)
      setCopied(label)
      setError('')
    } catch (e) {
      setError(String(e))
    }
  }
  const [l, t, r, b] = row.bounds
  const center = [Math.floor((l + r) / 2), Math.floor((t + b) / 2)]
  return (
    <aside className="wi-details">
      <header>
        <strong>{displayKind(row)}</strong>
        <span>#{row.id}</span>
        {displayKind(row) !== row.kind && <span>{row.kind}</span>}
        <div className="spacer" />
        <button className="icon" aria-label="复制控件属性" onClick={() => copy('属性', widgetText(row))}>
          {copied === '属性' ? <Check /> : <Copy />}
        </button>
        <button className="icon" aria-label="取消选择（Esc）" onClick={close}><X /></button>
      </header>
      {error && <div className="error-line">{error}</div>}
      <dl>
        {row.text != null && (
          <>
            <dt>文字</dt>
            <dd className="wi-text">
              <span>{row.text}</span>
              <button className="icon" aria-label="复制控件文字" onClick={() => copy('文字', row.text!)}>
                {copied === '文字' ? <Check /> : <Copy />}
              </button>
            </dd>
          </>
        )}
        <dt>位置</dt>
        <dd>
          x {row.bounds[0]}　y {row.bounds[1]}
        </dd>
        <dt>中心</dt>
        <dd>
          <button className="wi-center" data-hint="复制中心坐标，可粘贴到坐标框"
            onClick={() => copy('坐标', center.join(', '))}>
            x {center[0]}　y {center[1]}
            {copied === '坐标' ? <Check /> : <Copy />}
          </button>
        </dd>
        <dt>尺寸</dt>
        <dd>{size(row.bounds)} px</dd>
        {row.unclipped_bounds && (
          <>
            <dt>裁切前</dt>
            <dd>{size(row.unclipped_bounds)} px</dd>
          </>
        )}
        {row.visible != null && (
          <>
            <dt>可见</dt>
            <dd>{row.visible ? '是' : '否'}</dd>
          </>
        )}
        {parent && (
          <>
            <dt>父控件</dt>
            <dd>
              <button className="wi-parent" onClick={() => goTo(parent)}>
                {displayKind(parent)} #{parent.id}
              </button>
            </dd>
          </>
        )}
        {!!row.children && (
          <>
            <dt>子控件</dt>
            <dd>{row.children}</dd>
          </>
        )}
        {!!row.properties.length && (
          <>
            <dt>属性</dt>
            <dd className="wi-flags">
              {row.properties.map((flag) => (
                <span key={flag} title={flag}>
                  {labels[flag] ?? flag}
                </span>
              ))}
            </dd>
          </>
        )}
      </dl>
    </aside>
  )
}

export function Inspector(props: Props) {
  return <SessionTree key={props.token} {...props} />
}

function SessionTree({ token, active, pick, onMark }: Props) {
  const [tree, setTree] = useState<Tree>()
  const [follow, setFollow] = useState(true)
  const [closed, setClosed] = useState(new Set<string>())
  const [selected, setSelected] = useState<string>()
  const [hover, setHover] = useState<Row>()
  const [busy, setBusy] = useState<'read' | 'wait' | null>(null)
  const [error, setError] = useState('')
  const [hint, setHint] = useState('')
  const [query, setQuery] = useState('')
  const [coords, setCoords] = useState(false)
  const [point, setPoint] = useState('')
  const pending = useRef<{ id: string; wait: boolean } | null>(null)
  const lastPick = useRef<Point | null>(null)
  const list = useRef<HTMLDivElement>(null)
  const search = useRef<HTMLInputElement>(null)
  const mark = useRef(onMark)
  mark.current = onMark

  const visible = useMemo(() => {
    let hiddenBelow = Infinity
    return (
      tree?.rows.filter((row) => {
        if (row.depth > hiddenBelow) return false
        hiddenBelow = closed.has(row.path) ? row.depth : Infinity
        return true
      }) ?? []
    )
  }, [tree, closed])
  const current = visible.find((row) => row.path === selected)
  const matches = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q || coords) return []
    if (/^#\d+$/.test(q)) {
      const row = tree?.byId.get(Number(q.slice(1)))
      return row ? [row] : []
    }
    return (
      tree?.rows.filter((row) =>
        (displayKind(row) + ' ' + row.kind + ' #' + row.id + ' ' + (row.text ?? ''))
          .toLowerCase()
          .includes(q),
      ) ?? []
    )
  }, [query, tree, coords])
  const cursor = current ? matches.indexOf(current) : -1
  const found = useMemo(() => new Set(matches), [matches])

  function clearSelection() {
    setSelected(undefined)
    setQuery('')
    setHover(undefined)
    list.current?.focus({ preventScroll: true })
  }

  function reveal(view: Tree, row: Row) {
    setClosed((previous) => {
      const next = new Set(previous)
      let parent = row.parent
      while (parent != null) {
        const ancestor = view.byId.get(parent)!
        next.delete(ancestor.path)
        parent = ancestor.parent
      }
      return next
    })
    setSelected(row.path)
    setHover(undefined)
  }
  function cancel() {
    const job = pending.current
    pending.current = null
    if (job?.wait) void invoke('cancel_widget_wait', { request: job.id })
    setBusy(null)
  }
  async function read(at?: Point, wait = false, background = false) {
    if (!token) return
    if (!background) cancel()
    const request = crypto.randomUUID()
    const text = wait && !background && !coords ? query.trim() : ''
    pending.current = { id: request, wait }
    if (!background) {
      setHint('')
      setBusy(wait ? 'wait' : 'read')
      setError('')
      setHover(undefined)
    }
    try {
      const page = await invoke<Page>('widget_tree', {
        token,
        request,
        text: text || null,
        after: wait && !text ? tree?.revision : null,
      })
      if (request !== pending.current?.id) return
      const next = indexPage(page)
      setTree(next)
      if (background) {
        setHover((old) => old && next.rows.find((row) => row.path === old.path))
        setSelected((old) => (next.rows.some((row) => row.path === old) ? old : undefined))
        return
      }
      if (at) {
        setQuery('')
        setPoint(at.x + ' ' + at.y)
        const hit = hitTest(next, at)
        if (hit) reveal(next, hit)
        else {
          setSelected(undefined)
          setHint('这个位置没有可见控件')
        }
      } else if (text) {
        const match = next.rows.find((row) => row.text?.includes(text))
        if (match) reveal(next, match)
      } else if (!next.rows.some((row) => row.path === selected)) {
        setSelected(undefined)
      }
    } catch (e) {
      if (request !== pending.current?.id) return
      setError(String(e))
    } finally {
      if (request === pending.current?.id) {
        pending.current = null
        setBusy(null)
      }
    }
  }

  useEffect(() => {
    if (!active || !token) return
    const at = pick && pick !== lastPick.current ? pick : undefined
    let mounted = true
    if (at || follow || !tree)
      void read(at).then(() => {
        if (mounted) lastPick.current = pick
      })
    return () => {
      mounted = false
      cancel()
    }
  }, [active, token, pick])
  useEffect(() => {
    if (!active || !follow || !tree || busy || error || pending.current) return
    void read(undefined, true, true)
    const job = pending.current
    return () => {
      if (job && pending.current === job) cancel()
    }
  }, [active, follow, tree, busy, error])
  useEffect(() => {
    const node = hover ?? current
    mark.current(active && node && node.visible !== false ? node.bounds : null)
  }, [active, hover, current])
  useEffect(() => () => mark.current(null), [])
  useEffect(() => {
    const node = list.current?.querySelector('[aria-selected="true"]')
    if (node) node.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [current?.path])
  useEffect(() => {
    if (tree && matches.length && (!current || !matches.includes(current))) reveal(tree, matches[0])
  }, [matches])

  function jump(direction: number) {
    if (!tree || !matches.length) return
    const next = cursor < 0 ? 0 : (cursor + direction + matches.length) % matches.length
    reveal(tree, matches[next])
  }
  function toggle(row: Row) {
    if (!row.children) return
    setClosed((prev) => {
      const next = new Set(prev)
      if (next.has(row.path)) next.delete(row.path)
      else next.add(row.path)
      return next
    })
    setSelected(row.path)
  }
  function navigate(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (busy === 'wait') cancel()
      else clearSelection()
      return
    }
    if (!tree || !visible.length) return
    const i = current ? visible.indexOf(current) : -1
    let row = current ?? visible[0]
    switch (e.key) {
      case 'Home':
        row = visible[0]
        break
      case 'End':
        row = visible[visible.length - 1]
        break
      case 'ArrowDown':
        row = visible[Math.min(i + 1, visible.length - 1)]
        break
      case 'ArrowUp':
        row = visible[Math.max(i - 1, 0)]
        break
      case 'ArrowRight':
        if (closed.has(row.path)) toggle(row)
        else if (row.children) row = visible[i + 1]
        break
      case 'ArrowLeft':
        if (row.children && !closed.has(row.path)) toggle(row)
        else if (row.parent != null) row = tree.byId.get(row.parent)!
        break
      case 'Enter':
      case ' ':
        toggle(row)
        break
      default:
        return
    }
    e.preventDefault()
    setSelected(row.path)
    setHover(undefined)
  }

  return (
    <section className="wi-root">
      <div className="wi-tools">
        <button
          className="icon"
          aria-label={follow ? '暂停自动刷新' : '恢复自动刷新'}
          aria-pressed={!follow}
          onClick={() => setFollow(!follow)}
        >
          {follow ? <Pause size={15} /> : <Play size={15} />}
        </button>
        <button className="icon" aria-label="刷新控件树" disabled={!!busy || !active} onClick={() => read()}>
          <RefreshCw size={15} />
        </button>
        <button className="icon" aria-label="全部展开" onClick={() => setClosed(new Set())}>
          <UnfoldVertical size={16} />
        </button>
        <button
          className="icon"
          aria-label="全部折叠"
          onClick={() => {
            setClosed(new Set(tree?.rows.filter((row) => row.children).map((row) => row.path)))
            setSelected(undefined)
          }}
        >
          <FoldVertical size={16} />
        </button>
        <button
          className="icon"
          aria-pressed={coords}
          aria-label="输入坐标或右键点击模拟器画面"
          onClick={() => {
            setCoords(!coords)
            search.current?.focus()
          }}
        >
          <Crosshair size={16} />
        </button>
        <form
          onSubmit={(e) => {
            e.preventDefault()
            if (!coords) return jump(1)
            const pair = point.trim().match(/^(\d+)[ ,，]+(\d+)$/)
            if (!pair) return setHint('请输入像素坐标 x y')
            void read({ x: +pair[1], y: +pair[2] })
          }}
        >
          {!coords && <Search size={14} />}
          <input
            data-search
            ref={search}
            aria-label={coords ? '像素坐标' : '搜索控件'}
            placeholder={coords ? '像素坐标 x y，回车定位' : '查找文字、类型或 #编号'}
            value={coords ? point : query}
            onChange={(e) => (coords ? setPoint(e.target.value) : setQuery(e.target.value))}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return
              if (e.key === 'Escape') {
                if (busy === 'wait') cancel()
                setQuery('')
                setCoords(false)
              }
              if (e.key === 'Enter' && e.shiftKey && !coords) {
                e.preventDefault()
                jump(-1)
              }
            }}
          />
          {coords ? (
            <button type="submit">定位</button>
          ) : (
            query && (
              <>
                <small>
                  {cursor + 1}/{matches.length}
                </small>
                <button type="button" className="icon" aria-label="上一项" onClick={() => jump(-1)}>
                  <ChevronUp size={14} />
                </button>
                <button type="button" className="icon" aria-label="下一项" onClick={() => jump(1)}>
                  <ChevronDown size={14} />
                </button>
                <button type="button" className="icon" aria-label="清空" onClick={() => setQuery('')}>
                  <X size={14} />
                </button>
              </>
            )
          )}
        </form>
        {busy === 'wait' ? (
          <button onClick={cancel}>
            <X size={14} />
            取消等待
          </button>
        ) : !follow || (!coords && query.trim()) ? (
          <button
            disabled={!!busy || !tree}
            data-hint={
              !coords && query.trim() ? '等待屏幕文字包含当前输入，区分大小写' : '等待当前控件树发生变化'
            }
            onClick={() => read(undefined, true)}
          >
            <Timer size={15} />
            {!coords && query.trim() ? '等待文字' : '等待变化'}
          </button>
        ) : null}
        <span role="status">
          {busy === 'read' ? '读取中…' : tree && tree.layer + ' · ' + tree.rows.length}
        </span>
      </div>
      {hint && <div className="wi-stale">{hint}</div>}
      {active && error && (
        <div role="alert" className="wi-error">
          {error}
        </div>
      )}
      {active && !tree && !error && <div className="wi-empty">正在读取控件树…</div>}
      {!!tree && (
        <div className="wi-body">
          <div
            className="wi-tree"
            role="tree"
            aria-label="控件树"
            ref={list}
            tabIndex={0}
            aria-activedescendant={current && 'wi-' + current.id}
            onMouseLeave={() => setHover(undefined)}
            onKeyDown={navigate}
            onCopy={(event) => {
              if (!current || !window.getSelection()?.isCollapsed) return
              event.preventDefault()
              event.clipboardData.setData('text/plain', widgetText(current))
            }}
          >
            {visible.map((row) => {
              const Icon = row.kind === 'label' ? Type : ['img', 'image'].includes(row.kind) ? Image : Box
              return (
                <div
                  key={row.path}
                  id={'wi-' + row.id}
                  role="treeitem"
                  aria-level={row.depth + 1}
                  aria-expanded={row.children ? !closed.has(row.path) : undefined}
                  aria-selected={row === current}
                  data-match={found.has(row)}
                  style={{ paddingLeft: 8 + row.depth * 11 }}
                  className={row.visible === false ? 'wi-hidden' : ''}
                  onMouseEnter={() => setHover(row)}
                  onClick={() => {
                    setSelected(row.path)
                    list.current?.focus()
                  }}
                  onDoubleClick={() => toggle(row)}
                >
                  <span
                    className="wi-caret"
                    onClick={() => toggle(row)}
                    onDoubleClick={(e) => e.stopPropagation()}
                  >
                    {row.children > 0 &&
                      (closed.has(row.path) ? <ChevronRight size={14} /> : <ChevronDown size={14} />)}
                  </span>
                  <Icon size={13} />
                  <span title={row.kind}>{displayKind(row)}</span>
                  {row.text && <strong title={row.text}>{row.text}</strong>}
                  <small>#{row.id}</small>
                  <em>{size(row.bounds)}</em>
                </div>
              )
            })}
            {!visible.length && <div className="wi-empty">当前页面没有控件</div>}
          </div>
          {current ? (
            <Details
              key={current.path}
              row={current}
              close={clearSelection}
              parent={current.parent == null ? undefined : tree.byId.get(current.parent)}
              goTo={(row) => {
                setQuery('')
                reveal(tree, row)
                list.current?.focus()
              }}
            />
          ) : (
            <div className="wi-empty">
              <Crosshair size={20} />
              选择节点或右键点选设备画面
            </div>
          )}
        </div>
      )}
    </section>
  )
}
