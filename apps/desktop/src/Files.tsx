import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  ArrowUp,
  ArrowRight,
  ChevronRight,
  Copy,
  ChevronDown,
  Ellipsis,
  FolderOpen,
  Download,
  File,
  Folder,
  FolderPlus,
  Info,
  Link2,
  Pencil,
  RefreshCw,
  Trash2,
  Upload,
  X,
} from 'lucide-react'
import { useFileDrop } from './useFileDrop'
import { pickFile } from './api'
import './assets.css'

type Props = { offline?: string; token: string; active: boolean; folder?: { path: string } }
type Entry = { name: string; kind: number }
type Stat = { mode: number; mtime: number; size: number }
type Item = Entry & { path: string }
const parent = (path: string) => path.slice(0, path.lastIndexOf('/')) || '/'
type Edit = { folder: string; op: 'rename' | 'mkdir' | 'put' | 'remove'; source: string }
const labels = { rename: '重命名', mkdir: '新建目录', put: '上传', remove: '删除' }

function resolve(folder: string, name: string) {
  return name.startsWith('/') ? name : (folder === '/' ? '/' : folder + '/') + name
}

export function Files({ token, offline, active, folder: requested }: Props) {
  const opened = useRef<Props['folder']>(undefined)
  const [folder, setFolder] = useState('/')
  const [address, setAddress] = useState('/')
  // Only expanded directories have listings. Never walk the whole device.
  const [tree, setTree] = useState<Record<string, Entry[]>>({})
  const [selected, select] = useState<Item>()
  const [menu, setMenu] = useState<{ item: Item; x: number; y: number }>()
  const popup = useRef<HTMLDivElement>(null)
  const [edit, setEdit] = useState<Edit>()
  const [name, setName] = useState('')
  const [replace, setReplace] = useState(false)
  const [info, setInfo] = useState<{ path: string; stat: Stat }>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const target = selected ? (selected.kind === 4 ? selected.path : parent(selected.path)) : folder
  const pending = address !== folder
  const locked = busy || !!edit
  const drop = useFileDrop(
    active && !locked && !pending,
    (path) => {
      begin('put', path, path.split(/[\\/]/).pop(), target)
    },
    setError,
  )
  const fileTree = useRef<HTMLDivElement>(null)
  const [transfer, setTransfer] = useState('')

  async function copyPath(path: string) {
    try {
      await navigator.clipboard.writeText(path)
      setNotice('已复制 ' + path)
    } catch (error) {
      setError(String(error))
    }
  }

  function request<T>(op: string, path: string, args = {}) {
    if (offline) return invoke<T>('offline_files', { instance: offline, path, request: { op, ...args } })
    return invoke<T>('file_action', { token, path, request: { op, ...args } })
  }

  async function run(job: () => Promise<void>) {
    setBusy(true)
    setError('')
    setNotice('')
    setInfo(undefined)
    try {
      await job()
    } catch (e) {
      setError(String(e))
    } finally {
      setTransfer('')
      setBusy(false)
    }
  }

  function list(path: string) {
    return request<Entry[]>('list', path)
  }

  async function navigate(path: string) {
    const root = path.replace(/\/+$/, '') || '/'
    const entries = await list(root)
    setTree({ [root]: entries })
    setFolder(root)
    setAddress(root)
    select(undefined)
  }

  async function refresh() {
    const next: Record<string, Entry[]> = {}
    async function update(path: string) {
      const rows = await list(path)
      next[path] = rows
      for (const row of rows) {
        const sub = resolve(path, row.name)
        if (row.kind === 4 && tree[sub]) await update(sub)
      }
    }
    await update(folder)
    setTree(next)
    if (
      selected &&
      !next[parent(selected.path)]?.some((e) => e.name === selected.name && e.kind === selected.kind)
    )
      select(undefined)
  }

  useEffect(() => {
    setMenu(undefined)
    if (active && !locked && requested === opened.current) void run(refresh)
  }, [active])
  useEffect(() => {
    if (active && requested && requested !== opened.current && !locked) {
      opened.current = requested
      void run(() => navigate(requested.path))
    }
  }, [active, requested, locked])

  useEffect(() => {
    if (!menu) return
    const node = popup.current!
    node.showPopover()
    const bounds = node.getBoundingClientRect()
    node.style.left = Math.max(4, Math.min(menu.x, window.innerWidth - bounds.width - 6)) + 'px'
    node.style.top = Math.max(4, Math.min(menu.y, window.innerHeight - bounds.height - 6)) + 'px'
    node.focus()
  }, [menu])

  function focusRow(path: string) {
    const buttons = fileTree.current?.querySelectorAll<HTMLButtonElement>('.assets-name')
    Array.from(buttons ?? [])
      .find((button) => button.dataset.path === path)
      ?.focus()
  }

  function toggle(item: Item) {
    select(item)
    setInfo(undefined)
    if (item.kind !== 4) return
    const path = item.path
    if (tree[path]) {
      setTree(
        Object.fromEntries(
          Object.entries(tree).filter(([key]) => key !== path && !key.startsWith(path + '/')),
        ),
      )
    } else {
      void run(async () => {
        const entries = await list(path)
        setTree({ ...tree, [path]: entries })
        requestAnimationFrame(() => focusRow(path))
      })
    }
  }

  function properties(path: string) {
    void run(async () => setInfo({ path, stat: await request<Stat>('stat', path) }))
  }

  function begin(op: Edit['op'], source: string, name = '', dir = target) {
    setError('')
    setNotice('')
    setInfo(undefined)
    setReplace(false)
    setName(name)
    setEdit({ op, source, folder: dir })
  }

  function upload(dir: string) {
    void run(async () => {
      const local = await pickFile()
      if (local) begin('put', local, local.split(/[\\/]/).pop(), dir)
    })
  }

  function download(path: string) {
    void run(async () => {
      const local = await pickFile(true, path.split('/').at(-1))
      if (!local) return
      setTransfer('正在下载 ' + path)
      const size = await request<number>('get', path, { local })
      setNotice('已下载 ' + size.toLocaleString() + ' B 至 ' + local)
    })
  }

  function apply() {
    if (!edit) return
    const { op, source } = edit
    const dest = resolve(edit.folder, name)
    void run(async () => {
      if (op === 'put') {
        setTransfer('正在上传至 ' + dest)
        const bytes = await request<number>('put', dest, { local: source, replace })
        setNotice('已上传 ' + bytes.toLocaleString() + ' B 至 ' + dest)
      } else {
        await request(op, op === 'mkdir' ? dest : source, op === 'rename' ? { target: dest } : {})
        setNotice('已' + labels[op] + ' ' + (op === 'remove' ? source : dest))
      }
      setEdit(undefined)
      select(undefined)
      const next = { ...tree }
      if (op === 'remove' || op === 'rename') {
        for (const key of Object.keys(next)) {
          if (key === source || key.startsWith(source + '/')) delete next[key]
        }
        setTree(next)
      }
      // Reload just the affected parents, including a move between branches.
      const dirs = new Set([edit.folder])
      if (op !== 'remove' && next[parent(dest)]) dirs.add(parent(dest))
      for (const dir of dirs) {
        const entries = await list(dir)
        setTree((current) => ({ ...current, [dir]: entries }))
      }
    })
  }

  function openMenu(item: Item, x: number, y: number) {
    if (locked || pending) return
    select(item)
    setInfo(undefined)
    setMenu({ item, x, y })
  }

  function branch(path: string, depth = 0): React.ReactNode {
    const rows = tree[path]
    if (!rows) return null
    if (!rows.length)
      return (
        <div className="tree-empty" style={{ paddingLeft: 16 + depth * 16 }}>
          空目录
        </div>
      )
    return rows.map((entry) => {
      const item = { ...entry, path: resolve(path, entry.name) }
      const dir = item.kind === 4
      const expanded = !!tree[item.path]
      const Icon = dir ? (expanded ? FolderOpen : Folder) : item.kind === 10 ? Link2 : File
      const Chevron = expanded ? ChevronDown : ChevronRight
      return (
        <div key={item.path}>
          <div
            className="assets-file"
            data-selected={selected?.path === item.path}
            style={{ paddingLeft: 8 + depth * 16 }}
            onContextMenu={(e) => {
              e.preventDefault()
              openMenu(item, e.clientX, e.clientY)
            }}
          >
            <button
              className="assets-name"
              data-path={item.path}
              data-hint={item.path}
              disabled={locked || pending}
              aria-expanded={dir ? expanded : undefined}
              onClick={() => toggle(item)}
              onFocus={() => select(item)}
              onKeyDown={(e) => {
                if (e.key.startsWith('Arrow') || e.key === 'Home' || e.key === 'End') {
                  e.preventDefault()
                  if (e.key === 'ArrowLeft') {
                    if (dir && expanded) toggle(item)
                    else focusRow(path)
                  } else if (e.key === 'ArrowRight') {
                    if (!dir) return
                    if (!expanded) toggle(item)
                    else if (tree[item.path].length) focusRow(resolve(item.path, tree[item.path][0].name))
                  } else {
                    const rows = Array.from(
                      fileTree.current!.querySelectorAll<HTMLButtonElement>('.assets-name'),
                    )
                    const index = rows.indexOf(e.currentTarget)
                    const next =
                      e.key === 'Home'
                        ? 0
                        : e.key === 'End'
                          ? rows.length - 1
                          : index + (e.key === 'ArrowUp' ? -1 : 1)
                    rows[next]?.focus()
                  }
                }
                if (e.key === 'F2') begin('rename', item.path, item.name, path)
                if (e.key === 'Delete') begin('remove', item.path, '', path)
              }}
            >
              {dir ? <Chevron /> : <i />}
              <Icon />
              <span>{item.name}</span>
            </button>
            <div className="assets-inline">
              {item.kind === 8 && (
                <button
                  className="icon"
                  disabled={locked || pending}
                  aria-label="下载"
                  onClick={() => download(item.path)}
                >
                  <Download />
                </button>
              )}
              <button
                className="icon"
                aria-label="更多文件操作"
                disabled={locked || pending}
                onClick={(e) => {
                  const rect = e.currentTarget.getBoundingClientRect()
                  openMenu(item, rect.left, rect.bottom)
                }}
              >
                <Ellipsis />
              </button>
            </div>
          </div>
          {dir && expanded && branch(item.path, depth + 1)}
        </div>
      )
    })
  }

  return (
    <section className="assets-pane" aria-label="设备文件" {...drop} data-drop={'松开以上传到 ' + target}>
      {offline && <div className="assets-status">离线编辑 · /data 数据卷</div>}
      <form
        className="assets-bar"
        onSubmit={(e) => {
          e.preventDefault()
          void run(pending ? () => navigate(address) : refresh)
        }}
      >
        <button
          type="button"
          className="icon"
          aria-label="上级目录"
          disabled={locked || folder === '/'}
          onClick={() => void run(() => navigate(parent(folder)))}
        >
          <ArrowUp />
        </button>
        <input
          data-search
          aria-label="设备路径"
          value={address}
          disabled={locked}
          placeholder="设备绝对路径"
          onChange={(e) => setAddress(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Escape') setAddress(folder)
          }}
        />
        <button
          type="submit"
          className="icon"
          disabled={locked || !address}
          aria-label={pending ? '前往' : '刷新'}
        >
          {pending ? <ArrowRight /> : <RefreshCw />}
        </button>
        <button
          type="button"
          className="icon"
          aria-label="路径属性"
          disabled={locked || !address}
          onClick={() => properties(address)}
        >
          <Info />
        </button>
        <button
          type="button"
          className="icon"
          aria-label={'新建目录 · ' + target}
          disabled={locked || pending}
          onClick={() => begin('mkdir', target)}
        >
          <FolderPlus />
        </button>
        <button
          type="button"
          className="icon"
          aria-label={'上传到 ' + target}
          disabled={locked || pending}
          onClick={() => upload(target)}
        >
          <Upload />
        </button>
      </form>
      <div
        ref={fileTree}
        className="assets-scroll file-tree"
        key={folder}
        onScroll={() => setMenu(undefined)}
        onClick={(e) => {
          if (e.target === e.currentTarget) select(undefined)
        }}
      >
        {branch(folder)}
      </div>
      {menu && (
        <div
          className="menu-list file-popup"
          ref={popup}
          tabIndex={-1}
          popover="manual"
          onClick={() => setMenu(undefined)}
          onBlur={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget)) setMenu(undefined)
          }}
          onKeyDown={(e) => {
            if (e.key === 'Escape') setMenu(undefined)
          }}
        >
          {menu.item.kind === 4 && (
            <>
              <button onClick={() => begin('mkdir', menu.item.path)}>
                <FolderPlus />
                新建目录
              </button>
              <button onClick={() => upload(menu.item.path)}>
                <Upload />
                上传到此目录
              </button>
              <button onClick={() => void run(() => navigate(menu.item.path))}>
                <FolderOpen />
                在此目录查看
              </button>
            </>
          )}
          {menu.item.kind === 8 && (
            <button onClick={() => download(menu.item.path)}>
              <Download />
              下载到本机
            </button>
          )}
          <button onClick={() => begin('rename', menu.item.path, menu.item.name, parent(menu.item.path))}>
            <Pencil />
            重命名或移动
          </button>
          <button onClick={() => copyPath(menu.item.path)}>
            <Copy />
            复制路径
          </button>
          <button onClick={() => properties(menu.item.path)}>
            <Info />
            属性
          </button>
          <button
            className="assets-danger"
            onClick={() => begin('remove', menu.item.path, '', parent(menu.item.path))}
          >
            <Trash2 />
            删除
          </button>
        </div>
      )}
      {info && (
        <div className="assets-bar assets-meta">
          <strong title={info.path}>{info.path}</strong>
          <span>{info.stat.size.toLocaleString()} B</span>
          {!offline && <span>模式 {info.stat.mode.toString(8)}</span>}
          {!offline && <span>修改于 {new Date(info.stat.mtime * 1000).toLocaleString()}</span>}
          <button className="icon" aria-label="关闭属性" onClick={() => setInfo(undefined)}>
            <X />
          </button>
        </div>
      )}
      {edit && (
        <form
          className="assets-bar assets-edit"
          onSubmit={(e) => {
            e.preventDefault()
            apply()
          }}
          onKeyDown={(e) => {
            if (e.key === 'Escape' && !busy) setEdit(undefined)
          }}
        >
          {edit.op === 'remove' ? (
            <strong className="file-delete">永久删除 {edit.source}？</strong>
          ) : (
            <>
              <strong title={edit.folder}>{edit.folder}</strong>
              <input
                required
                autoFocus
                disabled={busy}
                aria-label="目标路径"
                placeholder="名称或设备绝对路径"
                value={name}
                onChange={(e) => setName(e.target.value)}
                onFocus={(e) => e.target.select()}
              />
              {edit.op === 'put' && (
                <label>
                  <input
                    type="checkbox"
                    checked={replace}
                    disabled={busy}
                    onChange={(e) => setReplace(e.target.checked)}
                  />
                  覆盖同名文件
                </label>
              )}
            </>
          )}
          <button type="button" disabled={busy} onClick={() => setEdit(undefined)}>
            取消
          </button>
          <button
            type="submit"
            className={edit.op === 'remove' ? 'assets-danger' : 'primary'}
            disabled={busy}
          >
            {edit.op === 'remove' && '确认'}
            {labels[edit.op]}
          </button>
        </form>
      )}
      <div className="assets-status" role="status">
        {busy ? transfer || '正在处理…' : notice || (!error && (selected?.path || folder))}
        {error && (
          <span className="assets-danger">
            {notice && '　刷新失败，'}
            {error}
          </span>
        )}
      </div>
    </section>
  )
}
