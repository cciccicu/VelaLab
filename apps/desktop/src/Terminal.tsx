import { useEffect, useRef, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import { Terminal as XTerm } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import { modified, modifier } from './platform'
import { shellOutput } from './useLogFeed'
import { Check, Code2, Copy, Eraser, Keyboard, Play, Unplug, X } from 'lucide-react'
import '@xterm/xterm/css/xterm.css'
import './terminal.css'

type Kind = 'nsh' | 'uart' | 'gdb'
type Props = {
  kind: Kind
  instance: string
  focused: boolean
  onConnection: (kind: Kind, connected: boolean) => void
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

export function Terminal({
  token,
  kind,
  active,
  ready,
  tools,
  dark,
  focused,
  onConnection,
  instance,
}: Props) {
  const gdb = kind === 'gdb'
  // Guest Tools owns one shell per boot. UART also has a single reader.
  const exclusive = kind === 'uart' || (kind === 'nsh' && !instance.startsWith('official/'))
  const host = useRef<HTMLDivElement>(null)
  const screen = useRef<XTerm | null>(null)
  const handle = useRef<number | null>(null)
  const editor = useRef<ReturnType<typeof lineEditor> | null>(null)
  const [stage, setStage] = useState<Stage>('idle')
  const [raw, setRaw] = useState(false)
  const [showCommand, setShowCommand] = useState(false)
  const [command, setCommand] = useState('')
  const [output, setOutput] = useState('')
  const [commandError, setCommandError] = useState('')
  const [pending, setPending] = useState(false)
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const id = window.setTimeout(() => setCopied(false), 1600)
    return () => clearTimeout(id)
  }, [copied])
  const connected = stage === 'online'
  const idle = stage === 'idle'

  useEffect(() => {
    if (!connected) return
    onConnection(kind, true)
    return () => onConnection(kind, false)
  }, [kind, connected, onConnection])

  function failure(message: unknown) {
    screen.current?.write('\r\n\x1b[31m' + String(message) + '\x1b[0m\r\n')
  }

  async function copyTerminal() {
    const term = screen.current
    if (!term) return
    const selected = term.hasSelection()
    if (!selected) term.selectAll()
    const text = term.getSelection()
    if (!selected) term.clearSelection()
    term.focus()
    if (!text) return
    try {
      await navigator.clipboard.writeText(text)
      setCopied(true)
    } catch (e) {
      failure(e)
    }
  }

  useEffect(() => {
    const term = new XTerm({
      convertEol: true,
      scrollback: 5000,
      cursorBlink: true,
      cursorStyle: 'bar',
      fontSize: 13,
      fontFamily: 'Consolas, "Microsoft YaHei UI", Menlo, "DejaVu Sans Mono", monospace',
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
      if (modified(event) && event.key.toLowerCase() === 'c' && (term.hasSelection() || event.shiftKey)) {
        if (event.type === 'keydown') {
          event.preventDefault()
          void copyTerminal()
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
    if (active && focused && connected && !showCommand) term.focus()
  }, [active, focused, connected, raw, showCommand])

  async function connect() {
    const decoder = new TextDecoder()
    const term = screen.current!
    editor.current?.reset()
    term.reset()
    setStage('connecting')
    const stream = new Channel<Packet>()
    stream.onmessage = (packet) => {
      if (packet instanceof ArrayBuffer) {
        if (kind === 'nsh' && screen.current === term) shellOutput(token, decoder.decode(packet, { stream: true }))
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

  // Do not auto-connect NSH on tab visit: Guest Tools owns a single shell per
  // boot, so leaving it disconnected until requested keeps CLI/MCP device_shell free.

  function toggle() {
    const id = handle.current
    if (id === null) return void connect()
    setStage('closing')
    disconnect(id).catch((err) => {
      failure(err)
      setStage('online')
    })
  }

  async function execute() {
    setPending(true)
    setOutput('')
    setCommandError('')
    try {
      if (kind === 'nsh' && instance.startsWith('official/')) {
        const { stdout, stderr } = await invoke<{ stdout: string; stderr: string }>('official_action', {
          token, request: { action: 'shell', arg: command },
        })
        setOutput([stdout, stderr].filter(Boolean).join('\n') || '已执行，无输出')
        return
      }
      const result = await invoke<string>('diagnostic', {
        token,
        instance,
        kind: gdb ? 'script' : kind === 'uart' ? 'serial' : 'shell',
        raw: false,
        arg: command,
      })
      if (kind === 'nsh') shellOutput(token, (result || '已执行，无输出') + '\n')
      setOutput(result || '已执行，无输出')
    } catch (e) {
      if (kind === 'nsh') shellOutput(token, `[错误] ${String(e)}\n`)
      setCommandError(String(e))
    } finally {
      setPending(false)
    }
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
    <div className="vl-terminal">
      <div className="term-actions">
        <span title={title} className={connected ? 'term-state online' : 'term-state'}>
          {title}
        </span>
        <button
          className="icon"
          aria-label={gdb ? '查看 GDB 脚本' : '单次命令'}
          data-hint={exclusive && !idle ? '请先断开交互终端，再执行单次命令' : undefined}
          disabled={
            !showCommand && (pending || (exclusive && !idle) || (kind === 'nsh' && (!ready || !tools)))
          }
          aria-pressed={showCommand}
          onClick={() => {
            setShowCommand(!showCommand)
            if (gdb && !showCommand) void execute()
          }}
        >
          <Code2 />
        </button>
        {kind === 'nsh' && connected && !showCommand && (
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
        {connected && !showCommand && (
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
          hidden={showCommand}
          aria-label={copied ? '已复制' : '复制终端内容'}
          data-hint={copied ? '已复制' : '复制选区，未选中时复制全部输出（' + modifier + '+Shift+C）'}
          onClick={copyTerminal}
        >
          {copied ? <Check /> : <Copy />}
        </button>
        <button
          className="icon"
          hidden={showCommand}
          aria-label="清屏"
          onClick={() => {
            screen.current?.clear()
            screen.current?.focus()
          }}
        >
          <Eraser size={15} />
        </button>
        <button
          hidden={showCommand && !connected}
          onClick={toggle}
          disabled={
            (exclusive && (showCommand || pending)) ||
            (!idle && !connected) ||
            !token ||
            (!connected && kind === 'nsh' && (!ready || !tools))
          }
        >
          {connected ? <Unplug size={14} /> : <Play size={13} />}
          {connected ? '断开' : '连接'}
        </button>
      </div>
      {showCommand && (
        <section className="term-command" onKeyDown={(e) => {
          if (e.key === 'Escape' && !e.nativeEvent.isComposing) setShowCommand(false)
        }}>
          <form
            className="row"
            onSubmit={(e) => {
              e.preventDefault()
              if (command.trim() && !pending) void execute()
            }}
          >
            {gdb ? (
              <strong>GDB 脚本</strong>
            ) : (
              <>
                <input
                  aria-label="单次命令"
                  placeholder="单次命令"
                  autoFocus
                  value={command}
                  readOnly={pending}
                  onChange={(e) => setCommand(e.target.value)}
                />
                <button type="submit" disabled={!command.trim() || pending}>
                  执行
                </button>
              </>
            )}
            <div className="spacer" hidden={!gdb} />
            {output && (
              <button
                type="button"
                className="icon"
                aria-label="复制输出"
                onClick={() => navigator.clipboard.writeText(output).catch((e) => setCommandError(String(e)))}
              >
                <Copy />
              </button>
            )}
            <button
              type="button"
              className="icon"
              aria-label="返回交互终端"
              onClick={() => {
                setShowCommand(false)
                screen.current?.focus()
              }}
            >
              <X />
            </button>
          </form>
          {pending && <small>正在读取…</small>}
          {output && <pre>{output}</pre>}
          {commandError && <pre className="error-line">{commandError}</pre>}
        </section>
      )}
      <div className="term-screen" hidden={showCommand} data-raw={raw} ref={host} />
    </div>
  )
}
