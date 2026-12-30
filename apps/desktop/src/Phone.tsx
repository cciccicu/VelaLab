import { useEffect, useRef, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import {
  ArrowDownLeft,
  ArrowUpRight,
  Check,
  Link2,
  MessageSquare,
  Paperclip,
  Pause,
  Play,
  Plus,
  RefreshCw,
  Send,
  X,
} from 'lucide-react'
import { pickFile } from './api'
import { ActionMenu } from './ActionMenu'
import './phone.css'

type Props = { token: string; active: boolean; xring: boolean }
type Message = {
  id: number
  at: string
  package: string
  direction: 'to_device' | 'from_device'
  data: { text: string } | { base64: string }
}
type Cursor = { session: string; after: number }
type Batch = { cursor: Cursor; missed: number; messages: Message[] }

export function Phone(props: Props) {
  return props.token ? (
    <Conversation key={props.token} {...props} />
  ) : (
    <div className="phone-empty">
      <MessageSquare size={18} />
      连接设备后可查看手机通信
    </div>
  )
}

function Conversation({ token, active, xring }: Props) {
  const [apps, setApps] = useState<string[]>([])
  const [target, setTarget] = useState('')
  const [draft, setDraft] = useState('')
  const [attachment, setAttachment] = useState('')
  const [messages, setMessages] = useState<Message[]>([])
  const [missed, setMissed] = useState(0)
  const [watch, setWatch] = useState(true)
  const [live, setLive] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [name, setName] = useState('')
  const feed = useRef<HTMLDivElement>(null)
  const editor = useRef<HTMLTextAreaElement>(null)
  const cursor = useRef<Cursor | null>(null)
  const pinned = useRef(true)

  function request<T>(op: string, args = {}) {
    return invoke<T>('phone_action', { token, request: { op, ...args } })
  }
  function accept(batch: Batch) {
    cursor.current = batch.cursor
    if (batch.missed) setMissed((n) => n + batch.missed)
    // Mirror the built-in companion's 128-message history in the display.
    if (batch.messages.length) setMessages((old) => old.concat(batch.messages).slice(-128))
  }
  async function run(job: () => Promise<void>) {
    setBusy(true)
    setError('')
    setNotice('')
    try {
      await job()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  function refresh() {
    void run(async () => {
      if (!watch) accept(await request<Batch>('history', { cursor: cursor.current }))
      setApps(await request<string[]>('apps'))
    })
  }
  useEffect(() => {
    if (active && !busy) refresh()
  }, [active])
  useEffect(() => {
    if (!active || !watch) return
    const stream = new Channel<Batch>()
    let open = true
    stream.onmessage = (batch) => {
      if (!open) return
      setLive(true)
      accept(batch)
    }
    void invoke('phone_messages', { token, stream, cursor: cursor.current }).catch((e) => {
      if (open) {
        setError('订阅中止，' + String(e))
        setWatch(false)
      }
    })
    return () => {
      open = false
      setLive(false)
      void invoke('phone_stop', { id: stream.id })
    }
  }, [active, watch, token])
  useEffect(() => {
    if (active && pinned.current && feed.current) feed.current.scrollTop = feed.current.scrollHeight
  }, [active, target, messages])

  function choose(app: string) {
    if (app !== target) {
      setAttachment('')
      setDraft('')
      setNotice('')
    }
    setTarget(app)
    setName('')
    pinned.current = true
  }
  function handoff(to: 'builtin' | 'astrobox' | 'h4') {
    void run(async () => {
      const port = await request<number | null>(to)
      if (to === 'builtin') {
        setNotice('已连接内置伴侣')
        setWatch(true)
        setApps(await request<string[]>('apps'))
      } else {
        setWatch(false)
        setNotice(
          to === 'h4' ? 'H4 独占端口 127.0.0.1:' + port : '已请求 AstroBox 接管，请在 AstroBox 确认连接',
        )
      }
    })
  }
  function peer(state: string) {
    if (state)
      void run(async () => {
        await request('peer', { package: target, state })
        setNotice(target + ' 的手机端状态通知已入队')
      })
  }
  const ready = !!target && !!(attachment || draft) && !busy
  function send() {
    if (!ready) return
    void run(async () => {
      const id = attachment
        ? await request<number>('file', { package: target, path: attachment })
        : await request<number>('text', { package: target, text: draft })
      if (attachment) setAttachment('')
      else setDraft('')
      setNotice('消息 #' + id + ' 已入队')
      pinned.current = true
      requestAnimationFrame(() => editor.current?.focus())
    })
  }

  const packages = new Set([...apps, ...messages.map((m) => m.package)])
  if (target) packages.add(target)
  const shown = target ? messages.filter((m) => m.package === target) : messages
  return (
    <section className="phone-pane">
      <div className="phone-tools">
        <strong>Interconnect</strong>
        <button disabled={busy} aria-label="刷新应用和记录" className="icon" onClick={refresh}>
          <RefreshCw size={14} />
        </button>
        <button
          disabled={busy}
          onClick={() => setWatch(!watch)}
          data-hint={watch ? '暂停订阅' : '订阅手机与设备的双向消息'}
        >
          {watch ? <Pause size={13} /> : <Play size={13} />}
          {live ? '订阅中' : watch ? '连接中' : '订阅'}
        </button>
        <span className="phone-info">{missed > 0 && '已缺失 ' + missed + ' 条历史记录'}</span>
        <ActionMenu
          label="模拟状态"
          title={target ? '向设备发送手机应用状态' : '请先选择一个应用'}
          disabled={!target || busy}
        >
          <button onClick={() => peer('connected')}>模拟已连接</button>
          <button onClick={() => peer('disconnected')}>模拟已断开</button>
          <button onClick={() => peer('uninstalled')}>模拟未安装</button>
        </ActionMenu>
        <ActionMenu label="切换伴侣" title="切换伴侣" icon={<Link2 />} disabled={busy}>
          <button onClick={() => handoff('astrobox')}>交给 AstroBox</button>
          {xring && <button onClick={() => handoff('h4')}>释放内置伴侣并打开 H4</button>}
          <button onClick={() => handoff('builtin')}>切回内置伴侣</button>
          <small>切回前，请先断开外部连接。</small>
        </ActionMenu>
      </div>
      <div className="phone-columns">
        <div className="phone-list">
          <form
            onSubmit={(e) => {
              e.preventDefault()
              if (name.trim()) choose(name.trim())
            }}
          >
            <input value={name} placeholder="输入应用包名" onChange={(e) => setName(e.target.value)} />
            <button aria-label="打开此会话" disabled={!name.trim()} className="icon">
              <Plus size={15} />
            </button>
          </form>
          <button aria-pressed={!target} onClick={() => choose('')}>
            全部消息<span>{messages.length}</span>
          </button>
          {[...packages].map((pkg) => (
            <button key={pkg} aria-pressed={target === pkg} onClick={() => choose(pkg)} data-hint={pkg}>
              <span>{pkg}</span>
              {target === pkg && <Check size={13} />}
            </button>
          ))}
        </div>
        <div className="phone-chat">
          <div
            ref={feed}
            className="phone-feed"
            onScroll={(e) => {
              const el = e.currentTarget
              pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < 18
            }}
          >
            {!shown.length && (
              <div className="phone-empty">
                <MessageSquare size={17} />
                {target ? '此应用暂无消息' : '暂无消息，选择应用或输入包名开始调试'}
              </div>
            )}
            {shown.map((m) => {
              const out = m.direction === 'to_device'
              return (
                <div className="phone-message" key={m.id}>
                  <time title={m.at + ' #' + m.id}>
                    {new Date(m.at).toLocaleTimeString('zh-CN', { hour12: false })}
                  </time>
                  <span title={out ? '手机发往设备' : '设备发往手机'}>
                    {out ? <ArrowUpRight size={14} /> : <ArrowDownLeft size={14} />}
                    {out ? '手机' : '设备'}
                  </span>
                  <div>
                    {!target && <button onClick={() => choose(m.package)}>{m.package}</button>}
                    <code>{'text' in m.data ? m.data.text : 'Base64  ' + m.data.base64}</code>
                  </div>
                </div>
              )
            })}
          </div>
          {(error || notice) && (
            <div className="phone-alert" role="status" data-error={!!error}>
              <span>{error || notice}</span>
              <button
                className="icon"
                aria-label="关闭提示"
                onClick={() => {
                  setError('')
                  setNotice('')
                }}
              >
                <X size={13} />
              </button>
            </div>
          )}
          <div className="phone-compose">
            <button
              className="icon"
              disabled={!target || busy}
              aria-label="发送文件原始字节"
              onClick={() =>
                run(async () => {
                  const path = await pickFile()
                  if (path) setAttachment(path)
                })
              }
            >
              <Paperclip size={15} />
            </button>
            {attachment ? (
              <button data-hint={attachment} disabled={busy} onClick={() => setAttachment('')}>
                {attachment.split(/[\\/]/).pop()}
                <X size={13} />
              </button>
            ) : (
              <textarea
                ref={editor}
                rows={1}
                disabled={!target}
                readOnly={busy}
                placeholder={target ? '输入消息，Enter 发送，Shift + Enter 换行' : '请先选择目标应用'}
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                    e.preventDefault()
                    send()
                  }
                }}
              />
            )}
            <button className="primary" onClick={send} disabled={!ready}>
              <Send size={13} />
              发送
            </button>
          </div>
        </div>
      </div>
    </section>
  )
}
