import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  Activity,
  Bug,
  Check,
  Clipboard,
  Code2,
  Cpu,
  HardDrive,
  List,
  Monitor,
  Play,
  RefreshCw,
  Terminal,
  Usb,
  Wrench,
} from 'lucide-react'
import { bytes, modelLabel, type Device, type Status } from './api'
import './diagnostics.css'
import { Picker } from './Picker'

type Props = {
  status?: Status
  overview?: object
  instance: string
  token: string
  raw: boolean
  active: boolean
}
const groups = [
  [
    '设备',
    [
      ['overview', '设备概览', Monitor],
      ['faults', '故障记录', Bug],
    ],
  ],
  [
    '运行状态',
    [
      ['system', '系统与内存', Activity],
      ['tasks', '任务列表', List],
      ['storage', '存储用量', HardDrive],
      ['hardware', '硬件读数', Cpu],
      ['guest', '调试服务', Wrench],
    ],
  ],
  [
    '调试',
    [
      ['script', 'GDB 脚本', Code2],
      ['actions', '连续操作', Play],
      ['shell', '单次 NSH', Terminal],
      ['serial', '串口命令', Usb],
    ],
  ],
] as const
type Kind = (typeof groups)[number][1][number][0]
const labels = new Map<Kind, string>()
for (const [, items] of groups) for (const [kind, label] of items) labels.set(kind, label)
const structured = (kind: Kind) => !['script', 'shell', 'serial'].includes(kind)
const hex = (n: number) => '0x' + n.toString(16).padStart(8, '0')
type Scalar = string | number | boolean | null | undefined
function Fields({ items }: { items: Record<string, Scalar> }) {
  return (
    <dl>
      {Object.entries(items).map(([key, value]) => (
        <div key={key}>
          <dt>{key}</dt>
          <dd>{typeof value === 'boolean' ? (value ? '是' : '否') : (value ?? '—')}</dd>
        </div>
      ))}
    </dl>
  )
}

type Registers = { pc: number; lr: number; sp: number; xpsr: number; exception: number }
type Faults = {
  session: string
  last_reset: { generation: number; reason: string; at: string } | null
  live: { registers: Registers; qmp: string } | null
  live_error: Issue | null
  uart: { registers: Registers | null; reason: string }[]
}
type Issue = { message: string }
type Overview = {
  status: Device & {
    started: string | null
    boot_generation: number | null
    boot: { state: 'starting' | 'ready' | 'failed'; error?: Issue } | null
    debug?: { gdb: number; uart: number }
    clock_error?: Issue
    worker_error?: Issue
    qmp_error?: Issue
  }
  config: { debug_service: 'enabled' | 'disabled' | 'removed' } | null
  resources: { rss_bytes: number; cpu_ms: number } | null
  diagnostics: { cpu_load: string | null } | null
  faults: Faults | null
  issues: Record<string, Issue>
}

function RegisterFields({ r }: { r: Registers }) {
  return (
    <Fields items={{ PC: hex(r.pc), LR: hex(r.lr), SP: hex(r.sp), xPSR: hex(r.xpsr), 异常号: r.exception }} />
  )
}

function FaultReport({ data }: { data: Faults }) {
  return (
    <>
      <h4>串口记录</h4>
      {!data.uart.length && <p>未检测到已知的串口故障记录</p>}
      {data.uart.map(({ reason, registers }, i) => (
        <div key={i}>
          <p>{reason}</p>
          {registers && <RegisterFields r={registers} />}
        </div>
      ))}
      {data.last_reset && (
        <p>
          最近复位　{new Date(data.last_reset.at).toLocaleString()}　{data.last_reset.reason}　代次{' '}
          {data.last_reset.generation}
        </p>
      )}
      {data.live_error && <p className="diag-error">{data.live_error.message}</p>}
      {data.live && (
        <>
          <h4>当前寄存器</h4>
          <RegisterFields r={data.live.registers} />
        </>
      )}
    </>
  )
}

function MemoryTrend({ bytesUsed }: { bytesUsed: number }) {
  const [samples, setSamples] = useState<number[]>([])
  useEffect(() => {
    setSamples((prev) => [...prev.slice(-29), bytesUsed])
  }, [bytesUsed])
  const max = Math.max(...samples, 1)
  return (
    <div className="memory-trend">
      <span>模拟器驻留内存　{bytes(bytesUsed)}</span>
      <svg viewBox="0 0 300 38" preserveAspectRatio="none" role="img" aria-label="最近 30 次驻留内存变化">
        {samples.map((value, i) => {
          const h = (36 * value) / max
          return (
            <rect key={i} x={i * 10} y={38 - h} width={8} height={h} rx="1">
              <title>{bytes(value)}</title>
            </rect>
          )
        })}
      </svg>
    </div>
  )
}

function Summary({ data }: { data: Overview }) {
  const { status: s, resources, config } = data
  const boot = s.boot && { ready: '已就绪', starting: '启动中', failed: '启动异常' }[s.boot.state]
  const service = config && { enabled: '启用', disabled: '停用', removed: '未安装' }[config.debug_service]
  return (
    <>
      <Fields
        items={{
          设备名称: s.display_name,
          设备型号: modelLabel(s.model_name, s.model),
          固件: s.version,
          分辨率: s.screen.join(' × '),
          启动状态: !s.pid ? '已关机' : boot,
          调试服务: service,
          设备负载: data.diagnostics?.cpu_load,
          复位代次: s.boot_generation,
          'QEMU 进程': s.pid,
          '累计 CPU': resources && resources.cpu_ms + ' ms',
          启动时间: s.started && new Date(s.started).toLocaleString(),
          'GDB 端口': s.debug?.gdb,
          'UART 端口': s.debug?.uart,
        }}
      />
      {[s.boot?.error, s.clock_error, s.worker_error, s.qmp_error, ...Object.values(data.issues)].map(
        (issue, i) =>
          issue && (
            <p key={i} className="diag-error">
              {issue.message}
            </p>
          ),
      )}
      {resources && <MemoryTrend bytesUsed={resources.rss_bytes} />}
      {data.faults && (data.faults.uart.length > 0 || data.faults.last_reset) && (
        <FaultReport data={data.faults} />
      )}
    </>
  )
}

type TaskList = {
  entries: {
    pid: number
    group: number | null
    name: string
    state: string
    priority: string
    cpu_load: string | null
    stack_used_bytes: number | null
    stack_bytes: number | null
  }[]
  missing: number[]
}
function Tasks({ data }: { data: TaskList }) {
  const [filter, setFilter] = useState('')
  const matches = data.entries.filter((item) =>
    (item.name + ' ' + item.pid).toLowerCase().includes(filter.trim().toLowerCase()),
  )
  return (
    <>
      <div className="diag-filter">
        <input
          type="search"
          data-search
          placeholder="搜索任务名或 PID"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        {matches.length} / {data.entries.length} 个任务
      </div>
      {!!data.missing.length && <p>未取得详情的 PID　{data.missing.join('、')}</p>}
      <table>
        <thead>
          <tr>
            <th>PID</th>
            <th>任务</th>
            <th>组</th>
            <th>状态</th>
            <th>优先级</th>
            <th>CPU</th>
            <th>栈使用 / 总量</th>
          </tr>
        </thead>
        <tbody>
          {matches.map((t) => (
            <tr key={t.pid}>
              <td>{t.pid}</td>
              <td>{t.name}</td>
              <td>{t.group ?? '—'}</td>
              <td>{t.state}</td>
              <td>{t.priority}</td>
              <td>{t.cpu_load ?? '—'}</td>
              <td>
                {bytes(t.stack_used_bytes)} / {bytes(t.stack_bytes)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  )
}

const sensors: Record<string, string> = {
  platform: '平台',
  battery_percent: '电量 (%)',
  battery_mv: '电压 (mV)',
  battery_load_ma: '负载 (mA)',
  power_connected: '已接电',
  charger_active: '正在充电',
  gnss_signal: 'GNSS 信号',
  gnss_samples: 'GNSS 采样',
  pvt_input: '温度原始值',
  pvt_samples: '温度采样',
  virtual_ms: '虚拟时钟 (ms)',
  acceleration_mg: '加速度 (mg)',
  angular_rate_mdps: '角速度 (m°/s)',
  magnetic_nt: '磁场 (nT)',
  light_adc: '光照 ADC',
  baro_pa: '气压 (Pa)',
  baro_centi_c: '温度 (0.01 °C)',
  imu_samples: 'IMU 采样',
  gyro_samples: '陀螺仪采样',
  imu_fifo_bytes: 'IMU 缓冲 (B)',
  mag_samples: '磁场采样',
  mag_consumed: '磁场读取',
  light_samples: '光照采样',
  baro_samples: '气压采样',
}

type Heap = {
  name: string
  total_bytes: number
  used_bytes: number
  free_bytes: number
  largest_free_bytes: number
}
type Responses = {
  overview: Overview
  faults: Faults
  tasks: TaskList
  guest: {
    target: string
    version: number
    requests: number
    echo: number
    uptime_ms: number
    virtual_ms: number
    service_start_ms: number
    realtime_ms: number
  }
  system: {
    kernel: string
    cpu_load: string | null
    service: { cpu_load: string | null }
    locale: string | null
    time_zone: string | null
    tutorial: boolean | null
    heaps: Heap[]
  }
  storage: {
    total_bytes: number
    free_bytes: number
    available_bytes: number
    block_bytes: number
    path: string
    fs_type: number
  }
  hardware: { readings: Record<string, Scalar | number[]> | null; [k: string]: unknown }
  actions: {
    type: 'wake' | 'delay' | 'tap' | 'swipe' | 'button' | 'crown'
    duration_ms?: number
    sent?: boolean
  }[]
  shell: string
  serial: string
  script: string
}
type Response = { [K in Kind]: { kind: K; data: Responses[K] } }[Kind]
function Report({ kind, data }: Response) {
  switch (kind) {
    case 'overview':
      return <Summary data={data} />
    case 'faults':
      return <FaultReport data={data} />
    case 'tasks':
      return <Tasks data={data} />
    case 'guest':
      return (
        <Fields
          items={{
            服务版本: data.version,
            请求数: data.requests,
            '运行时间 (ms)': data.uptime_ms,
            '虚拟时钟 (ms)': data.virtual_ms,
            '服务启动 (ms)': data.service_start_ms,
            设备时间: new Date(data.realtime_ms).toLocaleString(),
          }}
        />
      )
    case 'system':
      return (
        <>
          <Fields
            items={{
              内核: data.kernel,
              设备负载: data.cpu_load,
              服务负载: data.service.cpu_load,
              语言: data.locale,
              时区: data.time_zone,
              新手引导: data.tutorial,
            }}
          />
          <h4>堆内存</h4>
          <table>
            <thead>
              <tr>
                <th>名称</th>
                <th>总量</th>
                <th>已用</th>
                <th>剩余</th>
                <th>最大可用块</th>
              </tr>
            </thead>
            <tbody>
              {data.heaps.map((heap) => (
                <tr key={heap.name}>
                  <td>{heap.name}</td>
                  <td>{bytes(heap.total_bytes)}</td>
                  <td>{bytes(heap.used_bytes)}</td>
                  <td>{bytes(heap.free_bytes)}</td>
                  <td>{bytes(heap.largest_free_bytes)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )
    case 'storage': {
      const used = data.total_bytes - data.free_bytes
      return (
        <>
          <p>
            {data.path}　已用 {bytes(used)} / {bytes(data.total_bytes)}
          </p>
          {data.total_bytes > 0 && <progress value={used} max={data.total_bytes} />}
          <Fields
            items={{
              剩余: bytes(data.free_bytes),
              可用: bytes(data.available_bytes),
              块大小: bytes(data.block_bytes),
              文件系统类型: hex(data.fs_type),
            }}
          />
        </>
      )
    }
    case 'hardware': {
      const { readings, ...power } = data
      const fields = Object.entries({ ...power, ...readings }).map(([key, value]) => [
        sensors[key] ?? key,
        Array.isArray(value) ? value.join(' / ') : value,
      ])
      return <Fields items={Object.fromEntries(fields)} />
    }
    case 'actions':
      return (
        <ol>
          {data.map((step, i) => (
            <li key={i}>
              {
                {
                  wake: step.sent ? '已发送唤醒操作' : '无需唤醒',
                  delay: '已等待 ' + step.duration_ms + ' ms',
                  tap: '已点击',
                  swipe: '已滑动',
                  button: '已按键',
                  crown: '已旋转表冠',
                }[step.type]
              }
            </li>
          ))}
        </ol>
      )
  }
}

export function Diagnostics(props: Props) {
  if (!props.instance) return <div className="diag-empty">请先选择设备</div>
  return <DiagnosticPanel key={props.instance + '/' + props.token} {...props} />
}

function DiagnosticPanel({ instance, token, raw, active, status, overview }: Props) {
  const [kind, setKind] = useState<Kind>('overview')
  const [args, setArgs] = useState<Record<string, string>>({
    storage: '/data',
    actions: '[{"type":"wake"}, {"type":"delay","duration_ms":300}]',
  })
  const [result, setResult] = useState<Response>()
  const asText = () =>
    typeof result?.data === 'string' ? result.data : JSON.stringify(result?.data, null, 2)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [source, setSource] = useState(false)
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), 1600)
    return () => clearTimeout(timer)
  }, [copied])
  const sequence = useRef(0)
  const actions = kind === 'actions'
  const command = actions || kind === 'serial' || kind === 'shell'
  function unavailable(target: Kind) {
    if (target === 'overview') return false
    if (target === 'faults') return !status?.session
    if (!token) return true
    if (['shell', 'serial', 'script'].includes(target) && !status?.debug) return true
    return (
      ['system', 'tasks', 'storage', 'guest', 'shell'].includes(target) &&
      (!status?.tools || status.boot?.state === 'starting')
    )
  }
  const blocked = unavailable(kind)
  const arg = args[kind] ?? ''
  const setArg = (value: string) => setArgs({ ...args, [kind]: value })

  async function query(target: Kind, background = false) {
    const id = ++sequence.current
    if (!background) {
      setBusy(true)
      setCopied(false)
      setResult(undefined)
    }
    setError('')
    try {
      const data = await invoke<Responses[Kind]>('diagnostic', {
        instance,
        token,
        kind: target,
        raw,
        arg: args[target] ?? '',
      })
      if (sequence.current === id) setResult({ kind: target, data } as Response)
    } catch (e) {
      if (sequence.current === id) setError(String(e))
    } finally {
      if (sequence.current === id) setBusy(false)
    }
  }

  useEffect(() => {
    if (active && !blocked && !command && !busy) void query(kind, !!result)
  }, [active, kind, blocked])

  useEffect(() => {
    if (overview && !busy) choose('overview')
  }, [overview])

  useEffect(() => {
    if (
      !active ||
      blocked ||
      !token ||
      busy ||
      error ||
      !['overview', 'hardware', 'tasks', 'system', 'guest'].includes(kind)
    )
      return
    let timer: number
    let live = true
    async function update() {
      await query(kind, true)
      if (live) timer = window.setTimeout(update, 3000)
    }
    timer = window.setTimeout(update, 3000)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [active, token, busy, error, kind, blocked])

  function choose(target: Kind) {
    if (target === kind) return
    sequence.current++
    setKind(target)
    setSource(false)
    setCopied(false)
    setError('')
    setResult(undefined)
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(result ? asText() : error)
      setCopied(true)
    } catch (e) {
      setError(String(e))
    }
  }

  return (
    <div className="vl-diag">
      <nav aria-label="诊断分类">
        {groups.map(([title, items]) => (
          <div key={title}>
            <h4>{title}</h4>
            {items.map(([key, label, Icon]) => (
              <button
                key={key}
                aria-current={kind === key}
                disabled={busy || unavailable(key)}
                onClick={() => choose(key)}
              >
                <Icon size={15} />
                {label}
              </button>
            ))}
          </div>
        ))}
      </nav>
      <section>
        <form
          onSubmit={(e) => {
            e.preventDefault()
            if (!busy && !blocked) void query(kind)
          }}
        >
          <Picker<Kind>
            className="section-picker"
            label="诊断分类"
            value={kind}
            onChange={choose}
            disabled={busy}
            options={groups.flatMap(([group, items]) =>
              items.map(([value, label, Icon]) => ({
                group,
                value,
                label,
                icon: <Icon />,
                disabled: unavailable(value),
              })),
            )}
          />
          {kind === 'storage' || (command && !actions) ? (
            <input
              placeholder={kind === 'storage' ? '设备路径，默认 /data' : '输入单行命令'}
              required={command}
              value={arg}
              onChange={(e) => setArg(e.target.value)}
              disabled={busy}
            />
          ) : (
            <strong className={actions ? 'action-unit' : undefined}>
              {actions ? '设备像素 · 宿主时间 (ms)' : labels.get(kind)}
            </strong>
          )}
          {structured(kind) && (
            <button type="button" aria-pressed={source} onClick={() => setSource(!source)}>
              <Code2 size={15} />
              {source ? '查看摘要' : '原始结果'}
            </button>
          )}
          <button
            type="button"
            className="icon"
            aria-label={copied ? '已复制' : '复制原始结果'}
            disabled={!result && !error}
            onClick={copy}
          >
            {copied ? <Check size={15} /> : <Clipboard size={15} />}
          </button>
          <button
            type="submit"
            className={command ? 'primary' : ''}
            disabled={blocked || busy || (command && !arg.trim())}
          >
            {command ? <Play size={14} /> : <RefreshCw size={14} />}
            {command ? '执行' : '刷新'}
          </button>
        </form>
        {actions && (
          <textarea
            aria-label="连续操作数组"
            spellCheck={false}
            value={arg}
            onChange={(e) => setArg(e.target.value)}
            disabled={busy}
          />
        )}
        <div className="diag-output" key={kind}>
          {blocked && <p>此项在当前设备状态下暂不可用</p>}
          {!blocked && error && <pre className="diag-error">{error}</pre>}
          {busy && <p>{command ? '正在执行…' : '正在读取…'}</p>}
          {!blocked &&
            result !== undefined &&
            (result.data === '' ? (
              <p>已执行，无输出</p>
            ) : source || !structured(kind) ? (
              <pre>{asText()}</pre>
            ) : (
              <Report {...result} />
            ))}
        </div>
      </section>
    </div>
  )
}
