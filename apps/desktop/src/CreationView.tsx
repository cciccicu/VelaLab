import { useEffect, useState } from 'react'
import { Channel } from '@tauri-apps/api/core'
import { Check, Circle, LoaderCircle } from 'lucide-react'
import { bytes } from './api'

type Download = {
  stage: 'download'
  bytes: number
  total: number | null
  bytes_per_second: number
  finished: boolean
}
type Update =
  | Download
  | {
      stage:
        | 'preparing'
        | 'local'
        | 'cached'
        | 'connecting'
        | 'verifying'
        | 'image'
        | 'writing_data'
        | 'configuring'
        | 'tools'
        | 'saving'
    }

const steps = ['准备固件', '检查固件格式、机型和版本', '解包并生成系统镜像', '初始化设备', '保存设备']
const position = {
  preparing: 0,
  local: 0,
  cached: 0,
  connecting: 0,
  download: 0,
  verifying: 1,
  image: 2,
  writing_data: 3,
  configuring: 3,
  tools: 3,
  saving: 4,
}

export function useCreation() {
  const [update, setUpdate] = useState<Update>({ stage: 'preparing' })
  const [source, setSource] = useState('')
  function begin() {
    setUpdate({ stage: 'preparing' })
    setSource('')
    const progress = new Channel<Update>()
    progress.onmessage = (item) => {
      setUpdate(item)
      if (item.stage === 'local') setSource('本地文件')
      if (item.stage === 'cached') setSource('使用已缓存的固件')
      if (item.stage === 'download' && item.finished) {
        setSource(`已下载 ${bytes(item.bytes)} · 平均 ${bytes(item.bytes_per_second)}/s`)
      }
    }
    return progress
  }
  return { begin, update, source }
}

function duration(seconds: number) {
  return Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0')
}

function Transfer({ data }: { data: Download }) {
  const { bytes: received, total, bytes_per_second: speed } = data
  const eta = total && speed && received < total ? Math.ceil((total - received) / speed) : null
  return (
    <div className="creation-transfer">
      <progress aria-label="固件下载进度" value={total ? received : undefined} max={total ?? undefined} />
      <div>
        <span>
          {bytes(received)}
          {total && ' / ' + bytes(total)}
        </span>
        <span>{bytes(speed)}/s</span>
        {eta && <span>约剩 {duration(eta)}</span>}
      </div>
    </div>
  )
}

type Props = { name: string; version: string; update: Update; source: string }

export function CreationView({ name, version, update, source }: Props) {
  const [seconds, setSeconds] = useState(0)
  useEffect(() => {
    const start = performance.now()
    const timer = window.setInterval(() => setSeconds(Math.floor((performance.now() - start) / 1000)), 1000)
    return () => clearInterval(timer)
  }, [])
  const current = position[update.stage]
  const transfer = update.stage === 'download' && !update.finished ? update : null
  const labels = [...steps]
  if (update.stage === 'connecting') labels[0] = '连接固件下载源'
  if (transfer) labels[0] = '下载固件'
  if (update.stage === 'writing_data') labels[3] = '初始化数据分区'
  if (update.stage === 'configuring') labels[3] = '配置虚拟伴侣'
  if (update.stage === 'tools') labels[3] = '写入调试工具配置'
  return (
    <section className="creation-view">
      <div className="creation-info">
        <strong title={name}>{name}</strong>
        <span>固件 {version}</span>
        <span>已用 {duration(seconds)}</span>
      </div>
      <ol>
        {labels.map((label, index) => (
          <li key={index} aria-current={index === current ? 'step' : undefined}>
            {index < current ? (
              <Check className="done" />
            ) : index === current ? (
              <LoaderCircle className="active" />
            ) : (
              <Circle />
            )}
            <span>{label}</span>
            {index === 0 && source && <small>{source}</small>}
            {index === 0 && transfer && (
              <>
                {transfer.total && <strong>{Math.floor((100 * transfer.bytes) / transfer.total)}%</strong>}
                <Transfer data={transfer} />
              </>
            )}
          </li>
        ))}
      </ol>
    </section>
  )
}
