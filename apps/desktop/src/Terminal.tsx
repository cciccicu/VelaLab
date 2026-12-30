import { useEffect, useRef, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import { Terminal as XTerm } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import { Eraser, Keyboard, Play, Unplug } from 'lucide-react'
import '@xterm/xterm/css/xterm.css'
import './terminal.css'
import { Picker } from './Picker'

type Props = {
  token: string
  active: boolean
  tools: boolean
  ready: boolean
  dark: boolean
}

// The firmware's sh has FIFO stdin/stdout, with no TTY line discipline.
// Echo/edit at the xterm cursor, preserving stdin for programs that read it.
function lineEditor(term: XTerm, send: (data: string) => void, gdb: boolean) {
  const history: string[] = []
  let line: string[] = []
  let pos = 0
  let index = 0
  let draft = ''
  const left = (n: number) => (n > 0 ? '\x1b[' + n + 'D' : '')
  const cells = (chars: string[]) => chars.reduce((n, c) => n + (/[^\x00-\u2e7f]/u.test(c) ? 2 : 1), 0)
  function replace(chars: string[], next = chars.length) {
    term.write(left(cells(line.slice(0, pos))) + '\x1b[K' + chars.join('') + left(cells(chars.slice(next))))
    line = chars
    pos = next
  }
  function reset() {
    line = []
    pos = 0
    index = history.length
    draft = ''
  }
  function key(k: string) {
    switch (k) {
      case '\r':
      case '\n': {
        const text = line.join('')
        if (text && text !== history.at(-1)) history.push(text)
        term.write('\r\n')
        send(gdb ? text : text + '\n')
        reset()
        break
      }
      case '\x1b[A':
      case '\x1b[B':
        if (index === history.length) draft = line.join('')
        index = Math.min(history.length, Math.max(0, index + (k.endsWith('A') ? -1 : 1)))
        replace(Array.from(history[index] ?? draft))
        break
      case '\x1b[D':
        if (pos) replace(line, pos - 1)
        break
      case '\x1b[C':
        if (pos < line.length) replace(line, pos + 1)
        break
      case '\x1b[H':
      case '\x01':
        replace(line, 0)
        break
      case '\x1b[F':
      case '\x05':
        replace(line)
        break
      case '\x7f':
      case '\b':
        if (pos) replace([...line.slice(0, pos - 1), ...line.slice(pos)], pos - 1)
        break
      case '\x1b[3~':
        replace([...line.slice(0, pos), ...line.slice(pos + 1)], pos)
        break
      case '\x15':
        replace([])
        break
      case '\x0c':
        term.clear()
        break
      case '\x03':
        term.write('^C\r\n')
        if (!line.length || gdb) send(k)
        else send('\n')
        reset()
        break
      case '\x04':
        if (!line.length) send(gdb ? 'quit' : 'exit\n')
        break
      default:
        if (k < ' ') break
        if (pos === line.length) {
          term.write(k)
          line.push(k)
          pos++
        } else replace([...line.slice(0, pos), k, ...line.slice(pos)], pos + 1)
    }
  }
  return {
    reset,
    input(data: string) {
      if (data.startsWith('\x1b')) return key(data)
      for (const k of data.replace(/\r\n/g, '\r')) key(k)
    },
  }
}

type Stage = 'idle' | 'connecting' | 'online' | 'closing'
type Packet = { id: number } | ArrayBuffer
const disconnect = (id: number) => invoke<void>('terminal_input', { id, data: null })

const sessions = [
  { value: 'nsh', label: 'NSH', detail: '系统终端' },
  { value: 'uart', label: 'UART', detail: '调试串口' },
  { value: 'gdb', label: 'GDB', detail: '连接会暂停设备' },
] as const
type Kind = (typeof sessions)[number]['value']

export function Terminal(props: Props) {
  const [selected, select] = useState<Kind>('nsh')
  const [open, setOpen] = useState<Kind[]>(['nsh'])
  function switchTo(kind: Kind) {
    if (!open.includes(kind)) setOpen([...open, kind])
    select(kind)
  }
  return open.map((kind) => (
    <Pane key={props.token + kind} {...props} kind={kind} selected={kind === selected} select={switchTo} />
  ))
}

function Pane({
  token,
  kind,
  selected,
  active,
  ready,
  tools,
  dark,
  select,
}: Props & {
  kind: Kind
  selected: boolean
  select: (kind: Kind) => void
}) {
  const gdb = kind === 'gdb'
  const host = useRef<HTMLDivElement>(null)
  const screen = useRef<XTerm | null>(null)
  const handle = useRef<number | null>(null)
  const editor = useRef<ReturnType<typeof lineEditor> | null>(null)
  const attempted = useRef(false)
  const [stage, setStage] = useState<Stage>('idle')
  const [raw, setRaw] = useState(false)
  const connected = stage === 'online'
  const idle = stage === 'idle'

  function failure(message: unknown) {
    screen.current?.write('\r\n\x1b[31m' + String(message) + '\x1b[0m\r\n')
  }

  useEffect(() => {
    const term = new XTerm({
      convertEol: true,
      scrollback: 5000,
      cursorBlink: true,
      cursorStyle: 'bar',
      fontSize: 13,
      fontFamily: 'Consolas, "Microsoft YaHei UI", monospace',
      lineHeight: 1.25,
      disableStdin: true,
    })
    screen.current = term
    const fit = new FitAddon()
    term.loadAddon(fit)
    const element = host.current!
    term.open(element)
    const resize = new ResizeObserver(() => {
      if (element.clientWidth && element.clientHeight) fit.fit()
    })
    resize.observe(element)
    term.attachCustomKeyEventHandler((event) => {
      if (event.ctrlKey && event.key.toLowerCase() === 'c' && term.hasSelection()) {
        if (event.type === 'keydown') {
          event.preventDefault()
          navigator.clipboard.writeText(term.getSelection()).catch(failure)
        }
        return false
      }
      return true
    })
    let queue = Promise.resolve()
    const send = (data: string) => {
      const id = handle.current
      if (id !== null) {
        queue = queue.then(() => invoke<void>('terminal_input', { id, data })).catch(failure)
      }
    }
    const edit = lineEditor(term, send, gdb)
    editor.current = edit
    term.onData((data) => {
      if (kind === 'uart') send(data)
      else if (kind === 'nsh' && element.dataset.raw === 'true') send(data.replace(/\r/g, '\n'))
      else edit.input(data)
    })
    return () => {
      screen.current = null
      if (handle.current !== null) void disconnect(handle.current)
      handle.current = null
      resize.disconnect()
      term.dispose()
    }
  }, [kind, gdb])

  useEffect(() => {
    const term = screen.current!
    const ink = dark ? '#ededed' : '#202124'
    term.options.theme = {
      background: dark ? '#202022' : '#ffffff',
      foreground: ink,
      cursor: ink,
      cursorAccent: dark ? '#202020' : '#fff',
      selectionBackground: dark ? '#60779780' : '#9fc6ff80',
      red: dark ? '#ff9791' : '#b73327',
    }
  }, [dark])

  useEffect(() => {
    const term = screen.current!
    term.options.disableStdin = !connected
    if (active && selected && connected) term.focus()
  }, [active, selected, connected, raw])

  async function connect() {
    const term = screen.current!
    attempted.current = true
    editor.current?.reset()
    term.reset()
    setStage('connecting')
    const stream = new Channel<Packet>()
    stream.onmessage = (packet) => {
      if (packet instanceof ArrayBuffer) {
        if (screen.current === term) term.write(new Uint8Array(packet))
      } else if (screen.current !== term) {
        void disconnect(packet.id)
      } else {
        handle.current = packet.id
        setStage('online')
      }
    }
    try {
      await invoke('terminal_open', { token, kind, stream })
    } catch (err) {
      if (screen.current === term) failure(err)
    } finally {
      if (screen.current === term) {
        handle.current = null
        setStage('idle')
      }
    }
  }

  useEffect(() => {
    if (!active || !selected || !idle || attempted.current) return
    const term = screen.current
    queueMicrotask(() => {
      if (screen.current !== term || attempted.current) return
      if (kind === 'nsh' && token && ready && tools) void connect()
    })
  }, [active, selected, idle, token, ready, tools, kind])

  function toggle() {
    const id = handle.current
    if (id === null) return void connect()
    setStage('closing')
    disconnect(id).catch((err) => {
      failure(err)
      setStage('online')
    })
  }

  const title =
    stage === 'connecting'
      ? '正在连接…'
      : stage === 'closing'
        ? '正在断开…'
        : connected
          ? '已连接'
          : !token
            ? '请先启动设备'
            : gdb
              ? '连接会暂停设备'
              : kind === 'nsh' && !tools
                ? '未启用设备端调试工具'
                : kind === 'nsh' && !ready
                  ? '等待固件就绪'
                  : '未连接'

  return (
    <div className="vl-terminal" hidden={!selected}>
      <div className="term-actions">
        <Picker<Kind> label="终端会话" value={kind} onChange={select} options={[...sessions]} />
        <span title={title} className={connected ? 'term-state online' : 'term-state'}>
          {title}
        </span>
        {kind === 'nsh' && connected && (
          <button
            aria-pressed={raw}
            aria-label="按键直通"
            className={raw ? 'engaged' : ''}
            data-hint="直接把每次按键发给设备，适合需要即时输入的程序。此模式关闭本地回显和历史编辑。"
            onClick={() => {
              editor.current?.input('\x15')
              setRaw(!raw)
            }}
          >
            <Keyboard size={15} />
            <span className="term-direct">按键直通</span>
          </button>
        )}
        {connected && (
          <button
            onClick={() => {
              const term = screen.current!
              term.input('\x03')
              term.focus()
            }}
          >
            Ctrl+C
          </button>
        )}
        <button
          className="icon"
          aria-label="清屏"
          onClick={() => {
            screen.current?.clear()
            screen.current?.focus()
          }}
        >
          <Eraser size={15} />
        </button>
        <button
          onClick={toggle}
          disabled={(!idle && !connected) || !token || (!connected && kind === 'nsh' && (!ready || !tools))}
        >
          {connected ? <Unplug size={14} /> : <Play size={13} />}
          {connected ? '断开' : '连接'}
        </button>
      </div>
      <div className="term-screen" data-raw={raw} ref={host} />
    </div>
  )
}
