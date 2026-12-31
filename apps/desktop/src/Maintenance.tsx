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
