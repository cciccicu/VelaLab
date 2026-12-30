import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  ChevronLeft,
  Check,
  FolderOpen,
  Logs,
  Plus,
  Download,
  Ellipsis,
  Play,
  RefreshCw,
  RotateCcw,
  Square,
  Trash2,
  Upload,
  X,
} from 'lucide-react'
import { useFileDrop } from './useFileDrop'
import { pickFile } from './api'
import './assets.css'

type Props = {
  token: string
  active: boolean
  openFiles: (path: string) => void
  openLogs: (pid?: number | null) => void
}
type AppData = { program: string; directories: string[] }

const groups = { app: '快应用', face: '表盘', module: '模块' }
type Kind = keyof typeof groups
type App = {
  package: string
  name: string | null
  running: boolean | null
  pid: number | null
  program_version: number | null
  registered_version: number | null
  last_state: string | null
  last_transition: string | null
  pages: string[]
}
type Apps = { apps: App[]; issues: Record<string, { message: string }> }
type Registered = { name: string; package: string; version: number }
type Face = { id: string; title: string | null; current: boolean | null; version_code: number | null }
type Module = {
  id: string
  state_name: string
  version: number
  enabled: boolean | null
  slot: number
  update_pending: boolean
  has_previous: boolean
  activation_error: number
}
type Row = {
  running?: boolean | null
  current?: boolean | null
  id: string
  title: string
  state?: string
  fields?: Record<string, unknown>
  module?: Module
}
type Deployment = { confirmed: boolean; reboot_required: boolean | null }
type Installation = { status: 'skipped' | 'accepted' | 'confirmed'; details: { Canopus?: Deployment } }
type Transfer = { files: number; directories: number; bytes: number }
type Receipt = { label: string; details?: unknown }
type Pending = { installing?: boolean; label: string; detail: string; execute: () => void }
const installState = { skipped: '内容一致，已跳过', accepted: '已受理，尚未确认', confirmed: '已确认安装' }

function installationReceipt(type: Kind, result: Installation) {
  const reboot = result.details.Canopus?.reboot_required ? '，需要重启' : ''
  return { label: groups[type] + ' · ' + installState[result.status] + reboot, details: result }
}

function quickApp(a: App): Row {
  return {
    running: a.running,
    id: a.package,
    title: a.name || a.package,
    state: a.running == null ? '状态未知' : a.running ? '运行中' : '已停止',
    fields: {
      程序版本: a.program_version,
      登记版本: a.registered_version,
      PID: a.pid,
      页面: a.pages.join(' → '),
      最近状态: a.last_state,
      最近事件: a.last_transition,
    },
  }
}

function moduleRow(m: Module): Row {
  return {
    id: m.id,
    title: m.id,
    state: m.state_name,
    module: m,
    fields: {
      版本: m.version,
      槽位: m.slot,
      已启用: m.enabled,
      待更新: m.update_pending,
      可回退: m.has_previous,
      激活错误码: m.activation_error,
    },
  }
}

function Fields({ value }: { value: unknown }) {
  if (typeof value === 'boolean') return value ? '是' : '否'
  if (value == null || value === '') return '—'
  if (typeof value !== 'object') return String(value)
  const entries = Object.entries(value)
  if (!entries.length) return '无'
  return (
    <dl className="assets-fields">
      {entries.map(([key, part]) => (
        <div key={key}>
          <dt>{key}</dt>
          <dd>
            <Fields value={part} />
          </dd>
        </div>
      ))}
    </dl>
  )
}

export function Resources(props: Props) {
  const { token } = props
  const [{ kind, installation }, switchTo] = useState<{ kind: Kind; installation?: Installation }>({
    kind: 'app',
  })
  return (
    <Inventory
      key={token + kind}
      {...props}
      kind={kind}
      initial={installation}
      choose={(kind, installation) => switchTo({ kind, installation })}
    />
  )
}

function Inventory({
  token,
  active,
  kind,
  choose,
  openFiles,
  openLogs,
  initial,
}: Props & {
  kind: Kind
  initial?: Installation
  choose: (kind: Kind, installation?: Installation) => void
}) {
  const [list, setList] = useState<Row[]>([])
  const [source, setSource] = useState<{ packageId?: string; registered?: boolean }>({})
  const [filter, setFilter] = useState('')
  const [selected, setSelected] = useState('')
  const [page, setPage] = useState('')
  const [compare, setCompare] = useState(false)
  const [busy, setBusy] = useState(false)
  const [warning, setWarning] = useState('')
  const [error, setError] = useState('')
  const [receipt, setReceipt] = useState<Receipt | undefined>(
    () => initial && installationReceipt(kind, initial),
  )
  const [pending, setPending] = useState<Pending>()
  const [view, setView] = useState<Receipt>()
  const [preview, setPreview] = useState('')
  const [directories, setDirectories] = useState<AppData>()
  const [lookup, setLookup] = useState('')
  const [advanced, setAdvanced] = useState(false)
  const app = kind === 'app'
  const face = kind === 'face'
  const module = kind === 'module'
  const idLabel = app ? '包名' : face ? '表盘 ID' : '模块 ID'
  const query = filter.trim().toLowerCase()
  const visible = list.filter((row) => (row.title + ' ' + row.id).toLowerCase().includes(query))
  const selectedItem = visible.find((row) => row.id === selected)
  const id = selectedItem?.id ?? ''
  const mod = selectedItem?.module
  const locked = busy || !!pending
  const drop = useFileDrop(
    active && !locked,
    (path) => {
      const ext = path.split('.').at(-1)?.toLowerCase()
      const type =
        ext === 'rpk' ? 'app' : ext === 'canopus' ? 'module' : ext === 'face' || ext === 'bin' ? 'face' : kind
      setError('')
      setPending({
        label: '安装' + groups[type],
        detail: path,
        installing: true,
        execute: () => install(path, type),
      })
    },
    setError,
  )

  function request<T>(op: string, args = {}) {
    return invoke<T>('resource_action', { token, request: { op, ...args } })
  }

  async function run(job: () => Promise<void>, refreshing = false) {
    setPending(undefined)
    setBusy(true)
    setError('')
    if (!refreshing) setReceipt(undefined)
    try {
      await job()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  async function load({ packageId, registered }: typeof source = {}) {
    let rows: Row[]
    let warning = ''
    if (registered) {
      const data = await request<Registered[]>('registered')
      rows = data.map((a) => ({ id: a.package, title: a.name, fields: { 登记版本: a.version } }))
    } else if (app) {
      const data = await request<Apps>('apps', { id: packageId })
      rows = data.apps.map(quickApp)
      warning = Object.values(data.issues)
        .map((issue) => issue.message)
        .join(' · ')
    } else if (face) {
      const data = await request<Face[]>('faces')
      rows = data.map((f) => ({
        current: f.current,
        id: f.id,
        title: f.title || '未命名表盘',
        fields: { 版本: f.version_code },
        state: f.current == null ? '状态未知' : f.current ? '当前表盘' : '未选用',
      }))
    } else {
      rows = (await request<Module[]>('modules')).map(moduleRow)
    }
    setSource({ packageId, registered })
    setWarning(warning)
    setList(rows)
    if (!rows.some((r) => r.id === selected)) {
      setSelected('')
      setPage('')
      setPreview('')
      setDirectories(undefined)
      if (selected) setView(undefined)
    }
  }

  useEffect(() => {
    if (active && !locked) void run(() => load(source), true)
  }, [active])

  function select(id: string) {
    setPreview('')
    setDirectories(undefined)
    setAdvanced(false)
    setSelected(id)
    setPage('')
    setView(undefined)
    setReceipt(undefined)
    setError('')
  }

  function show(label: string, op: string) {
    void run(async () => {
      const details = await request(op, { id })
      setView({ label, details })
    })
  }

  function perform(job: () => Promise<Receipt>, refresh = false) {
    void run(async () => {
      setReceipt(await job())
      if (refresh) {
        try {
          await load(source)
        } catch (e) {
          setError('刷新失败，' + String(e))
        }
      }
    })
  }

  function confirm(label: string, execute: () => void, detail = id) {
    setError('')
    setReceipt(undefined)
    setPending({ label, detail, execute })
  }

  function install(file?: string, type = kind) {
    void run(async () => {
      const path = file ?? (await pickFile())
      if (!path) return
      const result = await request<Installation>('install', {
        kind: type,
        path,
        compare: type === kind && compare,
      })
      if (type !== kind) return choose(type, result)
      setReceipt(installationReceipt(type, result))
      if (result.status !== 'skipped') {
        setPreview('')
        setDirectories(undefined)
        try {
          await load(source)
        } catch (e) {
          setError('刷新失败，' + String(e))
        }
      }
    })
  }

  function transfer(importing: boolean) {
    void run(async () => {
      const path = await pickFile(!importing, id + '.zip')
      if (!path) return
      const execute = async () => {
        const result = await request<Transfer>(importing ? 'import' : 'export', { id, path })
        if (importing) setDirectories(undefined)
        setReceipt({
          label:
            (importing ? '已导入 ' : '已导出 ') +
            result.directories +
            ' 个目录，' +
            result.files +
            ' 个文件，' +
            result.bytes.toLocaleString() +
            ' B　' +
            path,
        })
      }
      if (importing) confirm('导入备份', () => void run(execute), id + '　' + path)
      else await execute()
    })
  }

  function deploy(op: string, enabled?: boolean, target = id) {
    perform(async () => {
      const result = await request<Deployment>(op, { id: target, enabled })
      return {
        label:
          (result.confirmed ? '已确认' : '已受理，尚未确认') + (result.reboot_required ? '，需要重启' : ''),
        details: result,
      }
    }, true)
  }

  function appAction(op: 'launch' | 'stop' | 'restart', id: string, page = '') {
    perform(async () => {
      if (op === 'stop') {
        const state = await request<string>(op, { id })
        return { label: id + (state === 'stopped' ? ' 已停止' : ' 已经停止') }
      }
      const pid = await request<number | null>(op, { id, page: page.trim() || null })
      return { label: id + (op === 'restart' ? ' 已重启，PID ' + pid : ' 启动请求已入队') }
    }, true)
  }

  function viewLogs() {
    void run(async () => {
      const data = await request<Apps>('apps', { id })
      const current = data.apps.find((row) => row.package === id)
      if (current?.running == null && Object.keys(data.issues).length) {
        setError(
          Object.values(data.issues)
            .map((issue) => issue.message)
            .join(' · '),
        )
        return
      }
      if (current) setList((prev) => prev.map((row) => (row.id === id ? quickApp(current) : row)))
      openLogs(current?.pid)
    })
  }

  function setFace(target: string) {
    perform(async () => {
      await request('set_face', { id: target })
      return { label: '已切换至 ' + target }
    }, true)
  }

  function quickAction(row: Row) {
    if (app)
      return row.running ? (
        <button
          className="icon"
          disabled={locked}
          aria-label={'停止 ' + row.title}
          onClick={() => appAction('stop', row.id)}
        >
          <Square />
        </button>
      ) : (
        <button
          className="icon"
          disabled={locked}
          aria-label={'启动 ' + row.title}
          onClick={() => appAction('launch', row.id)}
        >
          <Play />
        </button>
      )
    if (face)
      return row.current ? (
        <Check className="current-face" />
      ) : (
        <button disabled={locked} onClick={() => setFace(row.id)}>
          设为当前
        </button>
      )
    if (row.module?.enabled != null)
      return (
        <button disabled={locked} onClick={() => deploy('enable', !row.module!.enabled, row.id)}>
          {row.module.enabled ? '禁用' : '启用'}
        </button>
      )
  }

  function reload() {
    select('')
    setFilter('')
    void run(() => load())
  }

  function remove() {
    confirm(module ? '移除模块' : face ? '卸载表盘' : '卸载应用', () => {
      if (module) deploy('remove_module')
      else
        perform(async () => {
          await request(face ? 'remove_face' : 'uninstall', { id })
          return { label: '已卸载 ' + id }
        }, true)
    })
  }

  return (
    <section className="assets-pane" {...drop} data-drop="松开以安装资源">
      <div className="assets-bar">
        {(Object.keys(groups) as Kind[]).map((key) => (
          <button key={key} aria-pressed={kind === key} disabled={locked} onClick={() => choose(key)}>
            {groups[key]}
          </button>
        ))}
        <div className="assets-space" />
        <button
          className="icon"
          aria-label="刷新"
          disabled={locked}
          onClick={() => void run(() => load(source))}
        >
          <RefreshCw />
        </button>
        <button
          className="primary"
          onClick={() => install()}
          disabled={locked}
          data-hint="也可以拖入 RPK、表盘或 Canopus 模块"
        >
          <Plus />
          安装
        </button>
        <button
          className="icon"
          aria-label="更多选项"
          aria-pressed={advanced}
          disabled={locked}
          onClick={() => setAdvanced(!advanced)}
        >
          <Ellipsis />
        </button>
      </div>
      {advanced && (
        <fieldset className="assets-options" disabled={locked}>
          {!module && (
            <label>
              <input type="checkbox" checked={compare} onChange={(e) => setCompare(e.target.checked)} />
              仅安装内容有变化的{groups[kind]}
            </label>
          )}
          {app && (
            <>
              <form
                className="assets-bar"
                onSubmit={(e) => {
                  e.preventDefault()
                  select('')
                  setFilter('')
                  void run(() => load({ packageId: lookup.trim() }))
                }}
              >
                <input placeholder="完整包名" value={lookup} onChange={(e) => setLookup(e.target.value)} />
                <button className="outline" disabled={!lookup.trim()}>
                  查询单包
                </button>
              </form>
              <div className="assets-inline">
                <button
                  onClick={() => {
                    select('')
                    setFilter('')
                    void run(() => load({ registered: true }))
                  }}
                >
                  查看伴侣登记
                </button>
                <button
                  onClick={() =>
                    perform(async () => ({
                      label: (await request<boolean>('events'))
                        ? '已启用页面事件'
                        : '当前固件不支持页面事件开关',
                    }))
                  }
                >
                  启用页面事件
                </button>
              </div>
            </>
          )}
          {module && (
            <div className="assets-inline">
              <button onClick={() => show('综合状态', 'status')}>综合状态</button>
              <button onClick={() => show('设备环境', 'environment')}>设备环境</button>
              <button onClick={() => show('Supervisor', 'supervisor')}>Supervisor</button>
            </div>
          )}
        </fieldset>
      )}
      <div className="assets-split" data-detail={!!id || !!view}>
        <div className="assets-list">
          <input
            data-search
            type="search"
            placeholder={'搜索名称或' + idLabel}
            aria-label={'搜索' + groups[kind]}
            value={filter}
            disabled={locked}
            onChange={(e) => {
              select('')
              setFilter(e.target.value)
            }}
          />
          {(source.registered || source.packageId) && (
            <div className="assets-bar">
              <strong>{source.registered ? '伴侣登记' : source.packageId}</strong>
              <button onClick={reload} disabled={locked}>
                返回完整列表
              </button>
            </div>
          )}
          <div className="assets-scroll">
            {visible.map((row) => (
              <div
                className="asset-row"
                data-active={row.running || row.current}
                key={row.id}
                data-selected={id === row.id}
              >
                <button
                  className="assets-item"
                  disabled={locked}
                  aria-pressed={id === row.id}
                  onClick={() => select(row.id)}
                >
                  <span title={row.title}>{row.title}</span>
                  {row.id !== row.title && <small title={row.id}>{row.id}</small>}
                  {row.state && <small className="assets-state">{row.state}</small>}
                </button>
                {quickAction(row)}
              </div>
            ))}
            {!visible.length && !busy && !error && (
              <div className="assets-empty">
                {query ? '没有匹配的' : '暂无'}
                {groups[kind]}
              </div>
            )}
          </div>
        </div>
        <fieldset disabled={locked} className="assets-scroll assets-detail" key={id + (view?.label ?? '')}>
          {view ? (
            <>
              <div className="assets-bar">
                <strong>{view.label}</strong>
                <button aria-label="关闭详情" className="icon" onClick={() => setView(undefined)}>
                  <X />
                </button>
              </div>
              <Fields value={view.details} />
            </>
          ) : selectedItem ? (
            <>
              <div className="assets-bar">
                <button className="icon" aria-label="返回列表" onClick={() => select('')}>
                  <ChevronLeft />
                </button>
                <strong title={selectedItem.title}>{selectedItem.title}</strong>
                <button className="assets-danger" onClick={remove}>
                  <Trash2 />
                  {module ? '移除' : '卸载'}
                </button>
              </div>
              <div className="asset-id">
                {idLabel}　{id}
              </div>
              {app && (
                <>
                  <div className="assets-bar">
                    <input
                      placeholder="启动页面（可选）"
                      value={page}
                      onChange={(e) => setPage(e.target.value)}
                    />
                  </div>
                  <div className="assets-inline">
                    <button onClick={() => appAction('launch', id, page)}>
                      <Play />
                      启动
                    </button>
                    <button onClick={() => appAction('restart', id, page)}>
                      <RotateCcw />
                      重启
                    </button>
                    <button onClick={() => appAction('stop', id)}>
                      <Square />
                      停止
                    </button>
                    <button onClick={viewLogs} data-hint="按当前 PID 筛选，未运行时查看全部快应用日志">
                      <Logs />
                      查看日志
                    </button>
                  </div>
                  <details className="app-data" open>
                    <summary>应用数据</summary>
                    <div className="assets-inline">
                      <button
                        onClick={() =>
                          void run(async () => setDirectories(await request<AppData>('data', { id })))
                        }
                      >
                        <FolderOpen />
                        查看目录
                      </button>
                      <button disabled={!!selectedItem.running} onClick={() => transfer(false)}>
                        <Download />
                        导出
                      </button>
                      <button disabled={!!selectedItem.running} onClick={() => transfer(true)}>
                        <Upload />
                        导入
                      </button>
                      <button
                        className="assets-danger"
                        disabled={!!selectedItem.running}
                        onClick={() =>
                          confirm('清空应用数据', () =>
                            perform(async () => {
                              const count = await request<number>('clear', { id })
                              setDirectories(undefined)
                              return { label: '已移除 ' + count + ' 项' }
                            }),
                          )
                        }
                      >
                        清空数据
                      </button>
                    </div>
                    {selectedItem.running && <small>请先停止应用再导入、导出或清空数据。</small>}
                    {directories && (
                      <div className="app-directories">
                        {[directories.program, ...directories.directories].map((path) => (
                          <button key={path} onClick={() => openFiles(path)} title={path}>
                            <FolderOpen />
                            {path}
                          </button>
                        ))}
                      </div>
                    )}
                  </details>
                </>
              )}
              {face && (
                <>
                  <div className="assets-inline">
                    <button disabled={selectedItem.current === true} onClick={() => setFace(id)}>
                      <Check />
                      {selectedItem.current ? '当前表盘' : '设为当前表盘'}
                    </button>
                    <button
                      onClick={() =>
                        void run(async () => setPreview(await request<string>('preview', { id })))
                      }
                    >
                      {preview ? '刷新预览' : '查看预览'}
                    </button>
                  </div>
                  {preview && <img className="face-preview" src={preview} alt={selectedItem.title} />}
                </>
              )}
              {module && (
                <div className="assets-inline">
                  {mod?.enabled !== true && <button onClick={() => deploy('enable', true)}>启用</button>}
                  {mod?.enabled !== false && <button onClick={() => deploy('enable', false)}>禁用</button>}
                  <button onClick={() => deploy('activate')}>激活</button>
                  <button
                    disabled={mod?.has_previous === false}
                    onClick={() => confirm('回退版本', () => deploy('rollback'))}
                  >
                    回退版本
                  </button>
                  <button
                    disabled={mod?.update_pending === false}
                    onClick={() => confirm('取消待生效更新', () => deploy('cancel'))}
                  >
                    取消待生效更新
                  </button>
                </div>
              )}
              {selectedItem?.fields && <Fields value={selectedItem.fields} />}
            </>
          ) : (
            <div className="assets-empty">选择{groups[kind]}查看详情</div>
          )}
        </fieldset>
      </div>
      {pending && (
        <div className="assets-bar assets-edit">
          <strong className="file-delete">
            确认{pending.label} · {pending.detail}？
          </strong>
          <button onClick={() => setPending(undefined)}>取消</button>
          <button className={pending.installing ? 'primary' : 'assets-danger'} onClick={pending.execute}>
            确认{pending.label}
          </button>
        </div>
      )}
      <div className="assets-status" role="status">
        {busy ? (
          '正在处理…'
        ) : receipt?.details ? (
          <details>
            <summary>{receipt.label} · 查看回执</summary>
            <Fields value={receipt.details} />
          </details>
        ) : (
          (receipt?.label ?? (!error && visible.length + ' 项'))
        )}
        {error && <span className="assets-danger">{error}</span>}
        {warning && <span>清单可能不完整 · {warning}</span>}
      </div>
    </section>
  )
}
