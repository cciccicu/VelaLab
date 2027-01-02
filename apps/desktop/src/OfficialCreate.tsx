import { useEffect, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import { Picker } from './Picker'
import type { Controller } from './useDevice'

type Image = { id: string; version: string; recommended: string; fixed: boolean; experimental: boolean }
type Presets = { images: Image[]; runtimes: string[]; dpi: number[] }
type Update = { stage: string; label: string; received: number; total: number; speed: number }
const stages: Record<string, string> = {
  preparing: '准备组件', download: '下载', cache: '使用缓存', installed: '已安装', creating: '创建设备',
}
const shapes = [
  { value: 'circle', label: '圆形' },
  { value: 'rect', label: '矩形' },
  { value: 'pill-shaped', label: '胶囊形' },
]
const key = (image: Image) => image.id + '@' + image.version
let cachedPresets: Presets | undefined

function defaultImage(rows?: Presets) {
  return rows?.images.filter((row) => !row.experimental).sort((a, b) => b.version.localeCompare(a.version))[0]
}

export function useOfficialCreate(ctl: Controller, enabled: boolean) {
  const [presets, setPresets] = useState<Presets | undefined>(cachedPresets)
  const [image, setImage] = useState<Image | undefined>(() => defaultImage(cachedPresets))
  const [runtime, setRuntime] = useState('')
  const [shape, setShape] = useState('circle')
  const [width, setWidth] = useState(466)
  const [height, setHeight] = useState(466)
  const [density, setDensity] = useState(320)
  const [radius, setRadius] = useState(0)
  const [flavor, setFlavor] = useState('watch')
  const [error, setError] = useState('')
  const [name, setName] = useState('')
  const [update, setUpdate] = useState<Update>()
  useEffect(() => {
    if (!enabled) return
    let live = true
    void invoke<Presets>('official_manage', { request: { action: 'presets' }, progress: new Channel() })
      .then((rows) => {
        cachedPresets = rows
        if (!live) return
        setPresets(rows)
        setImage((prev) => (prev && rows.images.some((r) => key(r) === key(prev)) ? prev : defaultImage(rows)))
      }).catch((e) => { if (live) setError(String(e)) })
    return () => { live = false }
  }, [enabled])

  const label = image ? '官方 · ' + image.id : ''
  let n = 1
  while (ctl.catalogue.items.some((row) => row.instance === 'official/sdk-' + n)) n++
  const id = 'sdk-' + n
  const defaultName = label + (n === 1 ? '' : ' ' + n)
  const fixed = !!image?.fixed
  const screen = fixed ? { density } : {
    shape, width, height: shape === 'circle' ? width : height,
    density, flavor, radius: shape === 'rect' ? radius : 0,
  }
  async function create() {
    if (!image) throw new Error('未选择系统镜像')
    const progress = new Channel<Update>()
    progress.onmessage = setUpdate
    const request = { action: 'create', name: id, display_name: name.trim() || defaultName,
      image: key(image), runtime: runtime || undefined, screen }
    await invoke('official_manage', { request, progress })
    return 'official/' + id
  }

  const dimensions = (label: string, value: number, change: (n: number) => void, min = 101, max = 799) =>
    <label className="field inline">{label}
      <input type="number" required min={min} max={max} value={value} onChange={(e) => change(Number(e.target.value))} />
    </label>

  function fields() {
    if (error) return <p className="error-line">{error}</p>
    if (!presets || !image) return <p>正在读取官方镜像列表…</p>
    return <>
      <div className="field"><span>系统镜像</span>
        <Picker label="系统镜像" value={key(image)} options={presets.images.map((row) => ({
          value: key(row), label: row.id, detail: row.version + (row.experimental ? ' · 实验版' : ''),
        }))} onChange={(value) => { setImage(presets.images.find((row) => key(row) === value)); setRuntime('') }} />
      </div>
      <label className="field">设备名称<input value={name} placeholder={defaultName} onChange={(e) => setName(e.target.value)} /></label>
      {fixed ? <p>此 Miwear 镜像固定使用 466 × 466 圆屏手表。</p> : <>
        <div className="field inline"><span>设备类型</span>
          <Picker label="设备类型" value={flavor} options={[{ value: 'watch', label: '手表' }, { value: 'band', label: '手环' }]} onChange={setFlavor} />
        </div>
        <div className="field inline"><span>屏幕形状</span>
          <Picker label="屏幕形状" value={shape} options={shapes} onChange={setShape} />
        </div>
        {dimensions(shape === 'circle' ? '直径（像素）' : '宽度（像素）', width, setWidth)}
        {shape !== 'circle' && dimensions('高度（像素）', height, setHeight)}
        {shape === 'rect' && dimensions('圆角（像素）', radius, setRadius, 0, Math.floor(Math.min(width, height) / 2))}
      </>}
      <div className="field inline"><span>屏幕密度（DPI）</span>
        <Picker label="屏幕密度" value={String(density)} options={presets.dpi.map((n) => ({ value: String(n), label: String(n) }))} onChange={(n) => setDensity(Number(n))} />
      </div>
      <div className="field inline"><span>运行程序</span>
        <Picker label="运行程序" value={runtime || 'auto'} options={[
          { value: 'auto', label: '自动 · ' + image.recommended },
          ...presets.runtimes.map((value) => ({ value, label: value })),
        ]} onChange={(value) => setRuntime(value === 'auto' ? '' : value)} />
      </div>
      <p>使用独立的官方 SDK 数据目录，按需下载缺少的组件。需要 AIoT Toolkit 2.0.5。</p>
    </>
  }
  const progress = <div role="status">
    <p>{update ? stages[update.stage] + ' · ' + update.label : '正在准备…'}</p>
    {update?.stage === 'download' && <>
      <progress style={{ width: '100%' }} value={update.received} max={update.total} />
      <p>{(100 * update.received / update.total).toFixed(1)}% · {(update.received / 1048576).toFixed(1)} / {(update.total / 1048576).toFixed(1)} MiB · {update.speed.toFixed(1)} MiB/s</p>
    </>}
  </div>
  return { create, fields, progress, ready: !!image }
}
