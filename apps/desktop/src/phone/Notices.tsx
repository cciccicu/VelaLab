import { useRef, useState } from 'react'
import { Send, Undo2 } from 'lucide-react'
import { timestamp, type Panel } from './common'

export function Notices({ disabled, queue }: Panel) {
  const [source, setSource] = useState('velalab')
  const [id, setId] = useState('1')
  const number = useRef<HTMLInputElement>(null)
  const [last, setLast] = useState<{ source: string; id: number }>()
  const update = last?.source === source && last.id === Number(id)
  const identity = { source, id: Number(id) }
  return (
    <form
      className="phone-block"
      onSubmit={async (e) => {
        e.preventDefault()
        const fields = Object.fromEntries(new FormData(e.currentTarget))
        const notice = { ...fields, ...identity, time: timestamp(String(fields.time)) }
        if (await queue(update ? '更新通知' : '发送通知', 'post', { notice })) setLast(identity)
      }}
    >
      <div className="phone-form">
        <label className="phone-wide">
          通知来源
          <input required value={source} onChange={(e) => setSource(e.target.value)} />
        </label>
        <label>
          通知编号
          <input
            ref={number}
            required
            type="number"
            min="0"
            max="4294967295"
            value={id}
            onChange={(e) => setId(e.target.value)}
          />
        </label>
        <label>
          应用名
          <input required name="app_name" defaultValue="VelaLab" />
        </label>
        <label className="phone-wide">
          通知时间（留空为本机当前时间）
          <input name="time" type="datetime-local" step="1" />
        </label>
        <label>
          标题
          <input name="title" placeholder="与正文至少填写一项" />
        </label>
        <label>
          副标题
          <input name="subtitle" placeholder="选填" />
        </label>
        <label className="phone-full">
          正文
          <textarea name="text" rows={3} placeholder="输入通知内容" />
        </label>
      </div>
      <div className="phone-row">
        <button disabled={disabled} className="primary">
          <Send />
          {update ? '更新通知' : '发送通知'}
        </button>
        <button
          disabled={disabled || !source.trim() || !id}
          type="button"
          onClick={async () => {
            if (!number.current?.reportValidity()) return
            if ((await queue('撤回通知', 'withdraw', identity)) && update) setLast(undefined)
          }}
        >
          <Undo2 />
          撤回通知
        </button>
      </div>
      <small>使用同一来源和编号更新或撤回通知。入队后请在设备的通知中心核对。</small>
    </form>
  )
}
