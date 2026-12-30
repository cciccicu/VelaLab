import { useEffect, useRef, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import {
  ArrowDownLeft,
  ArrowUpRight,
  Check,
  MessageSquare,
  Paperclip,
  Pause,
  Play,
  Plus,
  RefreshCw,
  Send,
  X,
} from 'lucide-react'
import { pickFile } from '../api'
import { ActionMenu } from '../ActionMenu'
import { Picker } from '../Picker'
import { clock, type Request } from './common'

type Props = {
  token: string
  active: boolean
  connected: boolean
  disabled: boolean
  request: Request
  run: <T>(job: () => Promise<T>, success: (result: T) => string) => Promise<T | undefined>
}
type Message = {
  id: number
  at: string
  package: string
  direction: 'to_device' | 'from_device'
  data: { text: string } | { base64: string }
}
type Cursor = { session: string; after: number }
type Batch = { cursor: Cursor; missed: number; messages: Message[] }
type Feed = { messages: Batch } | { error: string }

export function Interconnect({ token, active, connected, disabled, request, run }: Props) {
  const [apps, setApps] = useState<string[]>([])
  const [target, setTarget] = useState('')
  const [custom, setCustom] = useState(false)
  const [draft, setDraft] = useState('')
  const [attachment, setAttachment] = useState('')
  const [messages, setMessages] = useState<Message[]>([])
  const [missed, setMissed] = useState(0)
  const [watch, setWatch] = useState(true)
  const [live, setLive] = useState(false)
  const [error, setError] = useState('')
  const [appsError, setAppsError] = useState('')
  const [refresh, setRefresh] = useState(0)
  const manualRead = connected && watch ? 0 : refresh
  const halted = !watch && !!error
  const feed = useRef<HTMLDivElement>(null)
  const editor = useRef<HTMLTextAreaElement>(null)
  const cursor = useRef<Cursor | null>(null)
  const pinned = useRef(true)

  useEffect(() => {
    if (!active || !connected) return
    let open = true
    setAppsError('')
    void request<string[]>('apps')
      .then((list) => {
        if (open) setApps(list)
      })
      .catch((e) => {
        if (open) setAppsError('读取应用失败 · ' + e)
      })
    return () => {
      open = false
    }
  }, [active, connected, request, refresh])

  useEffect(() => {
    if (!active || halted) return
    let open = true
    function failed(e: unknown) {
      if (!open) return
      setLive(false)
      setWatch(false)
      setError(String(e))
    }
    function accept(batch: Batch) {
      if (!open) return
      cursor.current = batch.cursor
      if (batch.missed) setMissed((n) => n + batch.missed)
      if (batch.messages.length) setMessages((old) => old.concat(batch.messages).slice(-128))
    }
    if (!watch || !connected) {
      void request<Batch>('history', { cursor: cursor.current }).then(accept, failed)
      return () => {
        open = false
      }
    }
    const stream = new Channel<Feed>()
    stream.onmessage = (event) => {
      if (!open) return
      if ('error' in event) return failed('订阅中止 · ' + event.error)
      setLive(true)
      accept(event.messages)
    }
    void invoke('phone_messages', { token, stream, cursor: cursor.current }).catch(failed)
    return () => {
      open = false
      setLive(false)
      void invoke('phone_stop', { id: stream.id })
    }
  }, [active, connected, watch, token, request, manualRead, halted])

  useEffect(() => {
    if (active && pinned.current && feed.current) feed.current.scrollTop = feed.current.scrollHeight
  }, [active, target, messages])

  function choose(app: string) {
    if (connected && disabled) return
    setCustom(false)
    if (app === target) return
    setTarget(app)
    setAttachment('')
    setDraft('')
    pinned.current = true
  }
  function peer(state: string) {
    void run(
      () => request('peer', { package: target, state }),
      () => target + ' 的手机应用状态已入队',
    )
  }
  const ready = !!target && !!(attachment || draft) && !disabled
  async function send() {
    if (!ready) return
    pinned.current = true
    const result = await run(
      () =>
        attachment
          ? request<number>('file', { package: target, path: attachment })
          : request<number>('text', { package: target, text: draft }),
      (id) => '消息 #' + id + ' 已入队',
    )
    if (result === undefined) return
    if (attachment) setAttachment('')
    else setDraft('')
    editor.current?.focus()
  }

  const packages = new Set([...apps, ...messages.map((m) => m.package)])
  if (target) packages.add(target)
  const shown = target ? messages.filter((m) => m.package === target) : messages
  return (
    <>
      <div className="phone-tools">
        {custom ? (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              const name = String(new FormData(e.currentTarget).get('package')).trim()
              if (name) choose(name)
            }}
          >
            <input autoFocus name="package" required placeholder="输入应用包名" aria-label="应用包名" />
            <button aria-label="打开会话" className="icon">
              <Check />
            </button>
          </form>
        ) : (
          <Picker
            label="选择应用"
            value={target}
            disabled={connected && disabled}
            options={[
              { value: '', label: '全部消息' },
              ...[...packages].map((value) => ({ value, label: value })),
            ]}
            search="搜索应用包名"
            onChange={choose}
          />
        )}
        <button
          className="icon"
          aria-label={custom ? '取消输入' : '输入包名'}
          onClick={() => setCustom(!custom)}
        >
          {custom ? <X /> : <Plus />}
        </button>
        <button
          className="icon"
          aria-label={connected && watch ? '刷新应用' : '刷新应用和消息'}
          onClick={() => {
            setError('')
            setRefresh((n) => n + 1)
          }}
        >
          <RefreshCw />
        </button>
        <button
          className="icon"
          disabled={!connected}
          aria-label={!connected ? '内置伴侣未连接' : live ? '暂停订阅' : watch ? '正在订阅' : '继续订阅'}
          onClick={() => {
            setWatch(!watch)
            setError('')
          }}
        >
          {watch && connected ? <Pause /> : <Play />}
        </button>
        <ActionMenu
          label="模拟状态"
          title={target ? '向设备发送手机应用状态' : '请先选择一个应用'}
          disabled={!target || disabled}
        >
          <button onClick={() => peer('connected')}>手机应用已连接</button>
          <button onClick={() => peer('disconnected')}>手机应用已断开</button>
          <button onClick={() => peer('uninstalled')}>手机应用未安装</button>
        </ActionMenu>
      </div>
      {(error || appsError || missed > 0 || !watch) && (
        <div className="phone-alert" data-error={!!error || !!appsError}>
          <span>
            {[error, appsError, missed > 0 && '已缺失 ' + missed + ' 条消息', !watch && '订阅已暂停']
              .filter(Boolean)
              .join(' · ')}
          </span>
        </div>
      )}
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
            {target ? '此应用暂无消息' : '选择应用或输入包名开始调试'}
          </div>
        )}
        {shown.map((m) => {
          const out = m.direction === 'to_device'
          return (
            <div className="phone-message" key={m.id}>
              <time title={m.at + ' #' + m.id}>{clock(m.at)}</time>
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
      <div className="phone-compose">
        <button
          className="icon"
          disabled={!target || disabled}
          aria-label="发送文件原始字节"
          onClick={() =>
            void pickFile()
              .then((path) => {
                if (path) setAttachment(path)
              })
              .catch((e) => setError(String(e)))
          }
        >
          <Paperclip />
        </button>
        {attachment ? (
          <button data-hint={attachment} onClick={() => setAttachment('')}>
            <span>{attachment.split(/[\\/]/).pop()}</span>
            <X size={13} />
          </button>
        ) : (
          <textarea
            ref={editor}
            rows={1}
            disabled={!target}
            readOnly={disabled}
            placeholder={
              !connected ? '请先连接内置伴侣' : target ? 'Enter 发送，Shift + Enter 换行' : '请先选择应用'
            }
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault()
                void send()
              }
            }}
          />
        )}
        <button className="primary" onClick={send} disabled={!ready}>
          <Send />
          发送
        </button>
      </div>
    </>
  )
}
