import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { RefreshCw } from 'lucide-react'
import type { Controller } from './useDevice'
import { DeviceClock } from './DeviceClock'
import { SettingEditor } from './SettingEditor'
import {
  labelFor,
  rangeText,
  sections,
  type Catalog,
  type Entry,
  type Reading,
  type Saved,
  type Value,
} from './systemSettings'

type Props = {
  ctl: Controller
  tools?: boolean
  languages: Map<string, string>
  busy: boolean
  setBusy: (busy: boolean) => void
}

const clock = '时间与语言'

export function DeviceSystem({ ctl, tools, languages, busy, setBusy }: Props) {
  const { instance, token, status } = ctl
  const [catalog, setCatalog] = useState<Catalog>()
  const [error, setError] = useState('')
  const [selected, setSelected] = useState('')
  const [revision, setRevision] = useState(0)
  useEffect(() => {
    let active = true
    void invoke<Catalog>('settings_catalog', { instance })
      .then((result) => {
        if (active) setCatalog(result)
      })
      .catch((e) => {
        if (active) setError(String(e))
      })
    return () => {
      active = false
    }
  }, [instance])

  const groups = Object.keys(sections).filter((name) => catalog?.entries.some((d) => d.key in sections[name]))
  const group = selected || groups[0] || clock
  const isClock = group === clock
  const connection = !ctl.running
    ? '设备已关机'
    : !token || !status
      ? '等待连接设备'
      : status.paused
        ? '设备已暂停，请继续运行后调整设置'
        : status.boot?.state === 'starting'
          ? '设备正在启动'
          : status.boot?.state === 'failed'
            ? (status.boot.error?.message ?? '设备启动失败')
            : ''
  const unavailable =
    connection ||
    (tools === false
      ? '请关机后在实例配置中启用设备端调试工具'
      : tools == null
        ? '等待读取实例配置'
        : !status?.debug
          ? '请以调试模式启动设备'
          : '')
  const readable = isClock ? !connection && tools === true : !unavailable
  if (!catalog && !error) return <small>正在读取固件设置目录…</small>
  return (
    <div className="device-system">
      <nav aria-label="设备系统分类">
        {[...groups, clock].map((name) => (
          <button
            key={name}
            type="button"
            aria-pressed={group === name}
            disabled={busy}
            onClick={() => setSelected(name)}
          >
            {name}
          </button>
        ))}
      </nav>
      <div className="system-panel">
        <div className="system-heading">
          <strong>{group}</strong>
          {readable && (
            <button type="button" disabled={busy} onClick={() => setRevision((v) => v + 1)}>
              <RefreshCw /> 重新读取
            </button>
          )}
        </div>
        {error && <div className="error-line">无法读取固件设置目录。{error}</div>}
        <div className="system-scroll" key={[group, token, status?.generation, revision, readable].join('/')}>
          {isClock ? (
            connection ? (
              <small>{connection}</small>
            ) : (
              <DeviceClock token={token} tools={tools} languages={languages} setBusy={setBusy} />
            )
          ) : (
            catalog && (
              <SettingsGroup
                group={group}
                catalog={catalog}
                token={token}
                unavailable={unavailable}
                busy={busy}
                setBusy={setBusy}
              />
            )
          )}
        </div>
      </div>
    </div>
  )
}

type GroupProps = Pick<Props, 'busy' | 'setBusy'> & {
  group: string
  token: string
  unavailable: string
  catalog: Catalog
}

type Result = { reading?: Reading; error?: string; saved?: string }

async function read(token: string, key: string): Promise<Result> {
  try {
    return { reading: await invoke<Reading>('read_setting', { token, key }) }
  } catch (e) {
    return { error: String(e) }
  }
}

function SettingsGroup({ group, token, catalog, unavailable, busy, setBusy }: GroupProps) {
  const [results, setResults] = useState<Record<string, Result>>({})
  const [writing, setWriting] = useState('')
  const labels = sections[group]
  const entries = Object.keys(labels)
    .map((key) => catalog.entries.find((entry) => entry.key === key))
    .filter((d): d is Entry => !!d)
  useEffect(() => {
    if (unavailable) return
    let active = true
    // The firmware processes one preferences request at a time. Stop on tab change.
    async function load() {
      for (const { key } of entries) {
        const result = await read(token, key)
        if (!active) return
        setResults((rows) => ({ ...rows, [key]: result }))
      }
    }
    void load()
    return () => {
      active = false
    }
  }, [group, catalog, token, unavailable])

  async function save(key: string, value: Value) {
    setBusy(true)
    setWriting(key)
    try {
      const { reading, commit } = await invoke<Saved>('write_setting', { token, key, value })
      const saved =
        commit === 'Confirmed'
          ? '设备已确认保存'
          : commit === 'Submitted'
            ? '已提交，设备未确认保存'
            : '已写入，由固件自行保存'
      setResults((rows) => ({ ...rows, [key]: { reading, saved } }))
      // Changing the schedule also changes the firmware's all-day and enabled flags.
      if (key === 'QuietHours' || key === 'QuietEnabled') {
        for (const other of entries) {
          if (other.key === key || !other.key.startsWith('Quiet')) continue
          const updated = await read(token, other.key)
          setResults((rows) => ({ ...rows, [other.key]: updated }))
        }
      }
    } catch (e) {
      const failure = e as { last?: Reading; message?: string }
      const error = failure.message ?? String(e)
      setResults((rows) => ({ ...rows, [key]: { reading: failure.last, error } }))
    } finally {
      setWriting('')
      setBusy(false)
    }
  }

  const loading = !unavailable && entries.some((d) => !results[d.key])
  return (
    <>
      <small className="system-hint">
        {unavailable
          ? unavailable + '。当前仅展示此固件支持的设置和取值。'
          : catalog.can_commit
            ? '更改会直接写入设备，同时提交设备上所有待保存的设置。'
            : '更改会直接写入设备，由固件自行保存。'}
      </small>
      {entries.map((entry) => {
        const { key, writable, values } = entry
        const label = labels[key]
        const result = results[key]
        const reading = result?.reading
        const live = reading?.live.Ok
        const published = reading?.published.Ok
        const different = published != null && JSON.stringify(published) !== JSON.stringify(live)
        const saving = writing === key
        return (
          <div className="system-item" key={key}>
            <div className="system-field">
              <div>
                <span>{label}</span>
                {!writable && <span className="access-label">只读</span>}
                {unavailable ? (
                  <small>{rangeText(entry)}</small>
                ) : (
                  typeof values === 'object' && 'Brightness' in values && <small>{rangeText(entry)}</small>
                )}
                {key === 'QuietHours' && writable && <small>应用时段会开启勿扰并关闭全天勿扰</small>}
                {writable && live === null && <small>尚未设置</small>}
              </div>
              {!unavailable &&
                (!result ? (
                  <small>读取中…</small>
                ) : live === undefined ? (
                  <small>当前值未知</small>
                ) : !writable ? (
                  <span>{live == null ? '未设置' : labelFor(entry, live)}</span>
                ) : (
                  <SettingEditor
                    key={JSON.stringify(live)}
                    entry={entry}
                    label={label}
                    value={live}
                    save={(value) => void save(key, value)}
                    disabled={busy || loading}
                  />
                ))}
            </div>
            {different && <small>设备已发布的值为 {labelFor(entry, published)}</small>}
            {reading?.live.Err && <div className="error-line">当前值读取失败。{reading.live.Err}</div>}
            {reading?.published.Err && (
              <div className="error-line">已发布的值读取失败。{reading.published.Err}</div>
            )}
            {result?.error && <div className="error-line">{result.error}</div>}
            {(saving || result?.saved) && <small role="status">{saving ? '正在保存…' : result.saved}</small>}
          </div>
        )
      })}
    </>
  )
}
