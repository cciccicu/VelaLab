import { useCallback, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Bluetooth, BluetoothConnected, X } from 'lucide-react'
import { ActionMenu } from './ActionMenu'
import { Picker } from './Picker'
import type { Status } from './api'
import { useEvents, type Panel, type Queued, type Request } from './phone/common'
import { Interconnect } from './phone/Interconnect'
import { Notices } from './phone/Notices'
import { Weather } from './phone/Weather'
import { Management } from './phone/Management'
import { Records } from './phone/Records'
import './phone.css'

type Props = { token: string; active: boolean; xring: boolean; bluetooth: Status['bluetooth'] }
const links = {
  connected: '内置伴侣已连接',
  disconnected: '内置伴侣已断开',
  connecting: '正在连接伴侣',
  lost: '伴侣连接中断',
  astrobox: '已交给 AstroBox',
}
const sections = [
  { value: 'chat', label: 'Interconnect' },
  { value: 'notice', label: '通知' },
  { value: 'weather', label: '天气' },
  { value: 'system', label: '设备管理' },
  { value: 'events', label: '通信记录' },
]
const actions = {
  builtin: '已连接内置伴侣',
  disconnect: '已断开内置伴侣',
  astrobox: '已请求 AstroBox 接管，请在 AstroBox 确认连接',
  h4: '独占 H4 端口',
}

export function Phone({ token, active, xring, bluetooth }: Props) {
  const [section, setSection] = useState('chat')
  const [busy, setBusy] = useState(false)
  const [feedback, setFeedback] = useState<{ text: string; error?: boolean }>()
  const connected = bluetooth === 'connected'
  const request: Request = useCallback(
    (op, args) => invoke('phone_action', { token, request: { op, ...args } }),
    [token],
  )
  const history = useEvents(active && section !== 'chat', request)

  async function run<T>(job: () => Promise<T>, success: (result: T) => string) {
    setBusy(true)
    setFeedback(undefined)
    try {
      const result = await job()
      setFeedback({ text: success(result) })
      return result
    } catch (e) {
      setFeedback({ text: String(e), error: true })
    } finally {
      setBusy(false)
    }
  }

  function switchLink(op: keyof typeof actions) {
    void run(
      () => request<number | null>(op),
      (port) => (op === 'h4' ? actions.h4 + ' 127.0.0.1:' + port : actions[op]),
    )
  }
  const panel: Panel = {
    disabled: busy || !connected || !active,
    events: history.events,
    queue: (label, op, args) =>
      run(
        () => request<Queued>(op, args),
        (queued) => label + '已入队 · 连接 ' + queued.link + ' · 入队前记录 #' + queued.before.sequence,
      ),
  }

  return (
    <section className="phone-pane">
      <div className="phone-bar">
        <nav>
          {sections.map(({ value, label }) => (
            <button key={value} aria-pressed={section === value} onClick={() => setSection(value)}>
              {label}
            </button>
          ))}
        </nav>
        <Picker label="通信功能" value={section} options={sections} onChange={setSection} />
        <div className="spacer" />
        <ActionMenu
          label={busy ? '处理中…' : bluetooth ? links[bluetooth] : '伴侣状态未知'}
          title="管理手机连接"
          icon={connected ? <BluetoothConnected /> : <Bluetooth />}
          disabled={!active || busy || bluetooth === 'connecting'}
        >
          {connected ? (
            <button onClick={() => switchLink('disconnect')}>断开内置伴侣</button>
          ) : (
            <button onClick={() => switchLink('builtin')}>连接内置伴侣</button>
          )}
          {bluetooth !== 'astrobox' && (
            <>
              <button onClick={() => switchLink('astrobox')}>交给 AstroBox</button>
              {xring && <button onClick={() => switchLink('h4')}>释放内置伴侣并打开独占 H4</button>}
            </>
          )}
          <small>切回内置伴侣前，请先断开外部连接。</small>
        </ActionMenu>
      </div>
      {feedback && (
        <div className="phone-alert" data-error={feedback.error} role="status">
          <span>{feedback.text}</span>
          <button className="icon" aria-label="关闭提示" onClick={() => setFeedback(undefined)}>
            <X size={13} />
          </button>
        </div>
      )}
      {section !== 'chat' && history.error && (
        <div className="phone-alert" data-error="true" role="alert">
          <span>读取通信记录失败 · {history.error}</span>
          <button onClick={history.resume}>重新读取</button>
        </div>
      )}
      <div className="phone-chat" hidden={section !== 'chat'}>
        <Interconnect
          token={token}
          active={active && section === 'chat'}
          connected={connected}
          disabled={panel.disabled}
          request={request}
          run={run}
        />
      </div>
      <div className="phone-scroll" hidden={section !== 'notice'}>
        <Notices {...panel} />
      </div>
      <div className="phone-scroll" hidden={section !== 'weather'}>
        <Weather {...panel} />
      </div>
      <div className="phone-scroll" hidden={section !== 'system'}>
        <Management {...panel} connected={connected} />
      </div>
      {section === 'events' && <Records events={history.events} missed={history.missed} />}
    </section>
  )
}
