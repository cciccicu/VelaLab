import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Check, Copy, LoaderCircle, RefreshCw } from 'lucide-react'
import type { Controller } from './useDevice'

type Props = { ctl: Controller; busy: boolean; setBusy: (busy: boolean) => void }
type Version = { board: string; version: string }
type Cache = {
  cached_bytes: number
  files: Record<string, { versions: Version[]; managed: boolean; cached_bytes: number; state: string }>
}
const size = (bytes: number) => (bytes / 1048576).toFixed(1) + ' MiB'

type DataDirStatus = {
  current: string
  default: string
  configured?: string | null
  env_override?: string | null
  config_file: string
}

type MoveHomeReport = {
  previous: string
  current: string
  migrated: boolean
  method: string
  config_file: string
  cleanup_error?: string | null
}

let cachedDataDir: DataDirStatus | undefined
let cachedFirmwareCache: Cache | undefined
let cachedUpdateStatus: UpdateStatus | undefined

export function DataDirectory({ ctl, busy, setBusy }: Props) {
  const [info, setInfo] = useState<DataDirStatus | undefined>(cachedDataDir)
  const [target, setTarget] = useState(() => cachedDataDir?.current ?? '')
  const [migrating, setMigrating] = useState(false)
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const load = () => invoke<DataDirStatus>('data_dir_status').then((data) => {
    cachedDataDir = data
    setInfo(data)
    setTarget((prev) => prev || data.current)
  })
  useEffect(() => { void load().catch((e) => setError(String(e))) }, [])

  async function pick() {
    setError('')
    try {
      const picked = await invoke<string | null>('pick_folder', { title: '选择用户数据目录' })
      if (picked) {
        // Picking a drive root (e.g. D:\ or /) cannot be used directly; suggest a velalab subfolder.
        const isRoot = /^[a-zA-Z]:[\\/]?$/.test(picked) || picked === '/'
        setTarget(isRoot ? picked.replace(/[\\/]?$/, picked.includes('\\') ? '\\velalab' : '/velalab') : picked)
      }
    } catch (e) {
      setError('无法打开目录选择器 · ' + String(e))
    }
  }

  async function apply(destination: string | null, migrate: boolean) {
    const cleaned = destination == null ? null : destination.trim().replace(/^"+|"+$/g, '')
    if (destination != null && !cleaned) return
    setBusy(true)
    setMigrating(migrate)
    setError('')
    setNotice('')
    try {
      const report = await invoke<MoveHomeReport>('move_data_dir', { destination: cleaned, migrate })
      cachedFirmwareCache = undefined
      setTarget(report.current)
      setNotice(
        report.migrated
          ? `已迁移并切换到 ${report.current}（MCP 与 VS Code 扩展会在下次操作自动生效）`
          : `已切换到 ${report.current}`,
      )
      if (report.cleanup_error) setError(report.cleanup_error)
      await load()
      await ctl.refresh(undefined, true)
    } catch (e) {
      setError(String(e))
    } finally {
      setMigrating(false)
      setBusy(false)
    }
  }

  const locked = busy || Boolean(info?.env_override)
  const cleanedTarget = target.trim().replace(/^"+|"+$/g, '')
  return <>
    <h3>用户数据目录</h3>
    <p className="setting-desc">保存所有模拟器实例、固件缓存和受管工具链。CLI、MCP、桌面端、VS Code 扩展与 Python SDK 共用同一配置。迁移时请指定专用空子目录（如 D:\velalab），不要直接选择盘符根目录。</p>
    {info?.env_override && (
      <p className="error-line">当前进程设置了 VELALAB_HOME（{info.env_override}），请先取消该环境变量再修改全局数据目录。</p>
    )}
    {error && <p className="error-line">{error}</p>}
    {busy && (
      <p role="status" style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
        <LoaderCircle size={14} className="spin" />
        {migrating ? '正在迁移数据目录，跨盘复制较大镜像可能需要片刻…' : '正在切换数据目录…'}
      </p>
    )}
    {!busy && notice && <p role="status">{notice}</p>}
    {info && <>
      <dl className="info-card">
        <div><dt>当前位置</dt><dd>{info.current}</dd></div>
        <div><dt>全局配置</dt><dd>{info.config_file}</dd></div>
      </dl>
      <div className="row">
        <input value={target} disabled={locked} onChange={(e) => setTarget(e.target.value)} placeholder="输入或选择专用空目录绝对路径（例如 D:\velalab）" />
        <button type="button" className="outline" disabled={locked} onClick={() => void pick()}>选择目录</button>
      </div>
      <div className="row" style={{ marginTop: 10 }}>
        <button type="button" className="primary" disabled={locked || !cleanedTarget} onClick={() => void apply(cleanedTarget, true)}>
          迁移数据并切换
        </button>
        <button type="button" className="outline" disabled={locked || !cleanedTarget} onClick={() => void apply(cleanedTarget, false)}>
          仅切换目录
        </button>
        {info.configured && (
          <button type="button" className="outline" disabled={locked} onClick={() => void apply(null, true)}>
            恢复默认位置
          </button>
        )}
      </div>
    </>}
  </>
}

export function FirmwareCache({ ctl, busy, setBusy }: Props) {
  const [cache, setCache] = useState<Cache | undefined>(cachedFirmwareCache)
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const read = () => invoke<Cache>('firmware_cache').then((data) => {
    cachedFirmwareCache = data
    setCache(data)
  })
  useEffect(() => { void read().catch((e) => setError(String(e))) }, [])
  async function remove(version: Version) {
    setBusy(true)
    setError('')
    setNotice('')
    try {
      const row = await invoke<{ result: string; marker_error?: string }>('remove_firmware', version)
      setNotice(row.result === 'removed' ? '已删除下载包' : row.result === 'protected' ? '文件受保护，已保留' : '下载包已不存在')
      if (row.marker_error) setError('清理缓存记录失败 · ' + row.marker_error)
      await read()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  const entries = cache ? Object.entries(cache.files).filter(([, row]) => row.state !== 'missing') : []
  return <>
    <h3>固件下载包 {cache && ' · ' + size(cache.cached_bytes)}</h3>
    <p className="setting-desc">删除不会清除设备存档。恢复出厂设置需要本地原厂全量包，删除后需要重新提供。</p>
    {error && <p className="error-line">{error}</p>}
    {notice && <p role="status">{notice}</p>}
    {cache && !entries.length && <p className="empty-hint">当前没有已缓存的固件下载包。</p>}
    {entries.map(([file, row]) => {
      const names = row.versions.map(({ board, version }) => {
        const model = ctl.catalogue.models.find((m) => m.id === board)
        return (model?.name ?? board) + ' · ' + version
      })
      return <div className="cache-entry" key={file}>
        <div title={file}>{[...new Set(names)].join('、')}<small>{size(row.cached_bytes)}{row.state !== 'present' && ' · 文件异常'}</small></div>
        {row.managed ? <button type="button" disabled={busy} onClick={() => void remove(row.versions[0])}>删除</button> : <small>非托管</small>}
      </div>
    })}
  </>
}

export type UpdateStatus = {
  current: string
  latest: string
  vsix?: string
  tag: string
  download: string
  release: string
  notes?: string[]
  available: boolean
  cached: boolean
  checked_at: string
}

export function UpdateCheck({ busy, setBusy }: Pick<Props, 'busy' | 'setBusy'>) {
  const [info, setInfo] = useState<UpdateStatus | undefined>(cachedUpdateStatus)
  const [error, setError] = useState('')
  const [copied, setCopied] = useState('')
  async function run(force: boolean) {
    if (force || !cachedUpdateStatus) setBusy(true)
    setError('')
    try {
      const next = await invoke<UpdateStatus>('check_update', { force })
      cachedUpdateStatus = next
      setInfo(next)
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  useEffect(() => { void run(false) }, [])
  function copyUrl(label: string, url: string) {
    void navigator.clipboard.writeText(url).then(() => {
      setCopied(label)
      window.setTimeout(() => setCopied((prev) => (prev === label ? '' : prev)), 1800)
    })
  }
  return <>
    <h3>版本与更新</h3>
    <p className="setting-desc">只读检查官网最新版本，不会自动覆盖安装。设置环境变量 VELALAB_NO_UPDATE_CHECK=1 可禁用启动时自动检查。</p>
    {error && <p className="error-line">{error}</p>}
    {info && (
      <>
        <dl className="info-card">
          <div><dt>当前版本</dt><dd>VelaLab {info.current}</dd></div>
          <div>
            <dt>最新版本</dt>
            <dd>
              VelaLab {info.latest}
              {info.available ? <span className="badge new">有更新</span> : <span className="badge">已是最新</span>}
            </dd>
          </div>
          <div><dt>下载地址</dt><dd>{info.download}</dd></div>
          <div><dt>发布说明</dt><dd>{info.release}</dd></div>
        </dl>
        {!!info.notes?.length && (
          <div className="update-notes">
            <strong>{info.available ? `VelaLab ${info.latest} 更新内容` : `当前版本（${info.latest}）更新内容`}</strong>
            <ul>
              {info.notes.map((line, i) => (
                <li key={i}>{line}</li>
              ))}
            </ul>
          </div>
        )}
      </>
    )}
    <div className="row" style={{ marginTop: 12 }}>
      <button type="button" className="primary" disabled={busy} onClick={() => void run(true)}>
        <RefreshCw className={busy ? 'spin' : undefined} />
        {busy ? '正在检查…' : '立即检查更新'}
      </button>
      {info && (
        <>
          <button type="button" className="outline" onClick={() => copyUrl('download', info.download)}>
            {copied === 'download' ? <Check /> : <Copy />}
            {copied === 'download' ? '已复制链接' : '复制下载链接'}
          </button>
          <button type="button" className="outline" onClick={() => copyUrl('release', info.release)}>
            {copied === 'release' ? <Check /> : <Copy />}
            {copied === 'release' ? '已复制链接' : '复制发布说明'}
          </button>
        </>
      )}
    </div>
  </>
}
