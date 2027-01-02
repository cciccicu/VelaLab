import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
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

export function DataDirectory({ ctl, busy, setBusy }: Props) {
  const [info, setInfo] = useState<DataDirStatus>()
  const [target, setTarget] = useState('')
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const load = () => invoke<DataDirStatus>('data_dir_status').then((data) => {
    setInfo(data)
    setTarget((prev) => prev || data.current)
  })
  useEffect(() => { void load().catch((e) => setError(String(e))) }, [])

  async function pick() {
    const picked = await invoke<string | null>('pick_folder', { title: '选择用户数据目录' }).catch(() => null)
    if (picked) setTarget(picked)
  }

  async function apply(destination: string | null, migrate: boolean) {
    setBusy(true)
    setError('')
    setNotice('')
    try {
      const report = await invoke<MoveHomeReport>('move_data_dir', { destination, migrate })
      setTarget(report.current)
      setNotice(
        report.migrated
          ? `已迁移并切换到 ${report.current}（运行中的 MCP 或 VS Code 扩展需重启生效）`
          : `已切换到 ${report.current}`,
      )
      if (report.cleanup_error) setError(report.cleanup_error)
      await load()
      await ctl.refresh(undefined, true)
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const locked = busy || Boolean(info?.env_override)
  return <>
    <h3>用户数据目录</h3>
    <p>保存所有模拟器实例、固件缓存和受管工具链。CLI、MCP、桌面端、VS Code 扩展与 Python SDK 共用同一配置。</p>
    {info?.env_override && (
      <p className="error-line">当前进程设置了 VELALAB_HOME（{info.env_override}），请先取消该环境变量再修改全局数据目录。</p>
    )}
    {error && <p className="error-line">{error}</p>}
    {notice && <p role="status">{notice}</p>}
    {info && <>
      <p><small>当前位置：{info.current}</small></p>
      <p><small>全局配置：{info.config_file}</small></p>
      <div className="row">
        <input value={target} disabled={locked} onChange={(e) => setTarget(e.target.value)} placeholder="输入或选择目标绝对路径" />
        <button type="button" className="outline" disabled={locked} onClick={() => void pick()}>选择目录</button>
      </div>
      <div className="row" style={{ marginTop: 10 }}>
        <button type="button" className="primary" disabled={locked || !target.trim()} onClick={() => void apply(target.trim(), true)}>
          迁移数据并切换
        </button>
        <button type="button" className="outline" disabled={locked || !target.trim()} onClick={() => void apply(target.trim(), false)}>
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
  const [cache, setCache] = useState<Cache>()
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const read = () => invoke<Cache>('firmware_cache').then(setCache)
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
  return <>
    <h3>固件下载包 {cache && ' · ' + size(cache.cached_bytes)}</h3>
    <p>删除不会清除设备存档。恢复出厂设置需要本地原厂全量包，删除后需要重新提供。</p>
    {error && <p className="error-line">{error}</p>}
    {notice && <p role="status">{notice}</p>}
    {cache && Object.entries(cache.files).map(([file, row]) => {
      if (row.state === 'missing') return null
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
  available: boolean
  cached: boolean
  checked_at: string
}

export function UpdateCheck({ busy, setBusy }: Pick<Props, 'busy' | 'setBusy'>) {
  const [info, setInfo] = useState<UpdateStatus>()
  const [error, setError] = useState('')
  async function run(force: boolean) {
    setBusy(true)
    setError('')
    try {
      setInfo(await invoke<UpdateStatus>('check_update', { force }))
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  useEffect(() => { void run(false) }, [])
  return <>
    <h3>版本与更新</h3>
    <p>只读检查官网最新版本，不会自动覆盖安装。设置环境变量 VELALAB_NO_UPDATE_CHECK=1 可禁用启动时自动检查。</p>
    {error && <p className="error-line">{error}</p>}
    {info && <>
      <p><small>当前版本：VelaLab {info.current}</small></p>
      <p><small>最新版本：VelaLab {info.latest}{info.vsix ? `（VS Code 扩展 ${info.vsix}）` : ''}</small></p>
      <p role="status">
        {info.available
          ? `发现新版本 VelaLab ${info.latest}，请前往官网下载升级：`
          : '当前已是最新版本。'}
      </p>
      <p><small>下载页：{info.download}</small></p>
      <p><small>发布说明：{info.release}</small></p>
    </>}
    <div className="row" style={{ marginTop: 10 }}>
      <button type="button" className="primary" disabled={busy} onClick={() => void run(true)}>
        立即检查更新
      </button>
    </div>
  </>
}
