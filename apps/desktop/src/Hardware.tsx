import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  Activity,
  Axis3d,
  BatteryMedium,
  Clock3,
  Compass,
  Gauge,
  MapPin,
  RefreshCw,
  RotateCw,
  Sun,
  Thermometer,
} from 'lucide-react'
import { batteryLabel, type Field, type Reading, type Scalar } from './sensors'
import './hardware.css'
import { Picker } from './Picker'
import { DeviceClock } from './DeviceClock'

interface Props {
  token: string
  xring: boolean
  readings: Reading[]
  restartAt: (level: number) => void
  restarting: boolean
  hardwareError: string
  refreshHardware: () => Promise<Reading[]>
}

const peripherals: Record<string, [string, typeof Sun]> = {
  battery_level: ['电量', BatteryMedium],
  battery: ['电池', BatteryMedium],
  temperature: ['芯片温度', Thermometer],
  gnss: ['卫星定位', MapPin],
  acceleration: ['加速度', Axis3d],
  gyroscope: ['陀螺仪', RotateCw],
  magnetic: ['磁场', Compass],
  motion: ['同步运动输入', Activity],
  light: ['环境光', Sun],
  barometer: ['气压计', Gauge],
  time: ['设备时间', Clock3],
  crown: ['光学表冠', RotateCw],
}

// The service describes each component's limits and wire units. Use ordinary
// decimal units in the form, then restore integer units for the write.
const units: Record<string, [string, number]> = {
  '0.01 °C': ['°C', 100],
  'µ°': ['°', 1_000_000],
  dm: ['m', 10],
  'cm/s': ['m/s', 100],
  '0.1°': ['°', 10],
  mdps: ['°/s', 1000],
  raw: ['原始值', 1],
}
const labels: Record<string, string> = {
  mg: '加速度',
  mdps: '陀螺仪',
  nt: '磁场',
  mv: '电压',
  load_ma: '负载',
  pa: '气压',
  centi_c: '温度',
  latitude_udeg: '纬度',
  longitude_udeg: '经度',
  altitude_dm: '海拔',
  speed_cms: '速度',
  course_deci_deg: '航向',
  temperature: '传感器输入',
  battery_level: '电量',
}

function fieldValue(form: FormData, field: Field) {
  const scale = units[field.unit]?.[1] ?? 1
  const numbers = form.getAll(field.name).map((v) => Math.round(Number(v) * scale))
  return field.count === 1 ? numbers[0] : numbers
}

function Fields({ field, value }: { field: Field; value?: Scalar }) {
  const { name, count } = field
  const [unit, scale] = units[field.unit] ?? [field.unit, 1]
  const min = field.min / scale
  const max = field.max / scale
  const values = Array.isArray(value) ? value : [value]
  const [single, setSingle] = useState(String(value))
  const slider = name === 'battery_level' || name === 'temperature'
  const names = count === 3 ? ['X', 'Y', 'Z'] : count === 2 ? ['通道 0', '通道 1'] : ['']
  return (
    <>
      {slider && (
        <input
          className="hw-slider"
          type="range"
          style={{ '--level': ((Number(single) - min) / (max - min)) * 100 + '%' } as React.CSSProperties}
          value={single}
          min={min}
          max={max}
          aria-label={labels[name]}
          onChange={(e) => setSingle(e.target.value)}
        />
      )}
      {names.map((axis, i) => {
        const initial = values[i]
        const numeric = typeof initial === 'number' ? initial / scale : undefined
        const attrs = slider
          ? { value: single, onChange: (e: React.ChangeEvent<HTMLInputElement>) => setSingle(e.target.value) }
          : { defaultValue: numeric }
        return (
          <label key={axis} title={min + ' … ' + max + ' ' + unit}>
            <span>
              {labels[name]} {axis} <small>{unit}</small>
            </span>
            <input
              type="number"
              name={name}
              min={min}
              max={max}
              step={1 / scale}
              required
              placeholder={min + ' … ' + max}
              {...attrs}
            />
          </label>
        )
      })}
    </>
  )
}

function Sensor({
  row,
  write,
  restartAt,
}: {
  row: Reading
  write: (value: unknown) => void
  restartAt?: (level: number) => void
}) {
  const { input, type, value } = row
  if (input.kind === 'boolean')
    return (
      <div className="hw-actions">
        <span>{value ? '电源已连接' : '电源已断开'}</span>
        <button className="primary" onClick={() => write(!value)}>
          {value ? '断开电源' : '接入电源'}
        </button>
      </div>
    )
  const fields = input.kind === 'object' ? input.fields : [{ ...input, name: type }]
  const nullable = input.kind === 'object' && input.nullable
  const object = value as Record<string, Scalar>
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        const data = new FormData(e.currentTarget)
        if (restartAt && (e.nativeEvent as SubmitEvent).submitter?.getAttribute('value') === 'restart') {
          restartAt(Number(data.get('battery_level')))
          return
        }
        write(
          input.kind === 'object'
            ? Object.fromEntries(fields.map((f) => [f.name, fieldValue(data, f)]))
            : fieldValue(data, fields[0]),
        )
      }}
    >
      <div className="hw-inputs">
        {fields.map((field) => (
          <Fields
            key={field.name}
            field={field}
            value={input.kind === 'object' ? object[field.name] : (value as Scalar)}
          />
        ))}
      </div>
      <div className="hw-actions">
        {nullable && (
          <>
            <span>{object.signal ? '有信号' : '无信号'} · 设备仅回报信号状态</span>
            <button type="button" onClick={() => write(null)}>
              关闭信号
            </button>
          </>
        )}
        <button className="primary">{nullable ? '发送定位' : '应用'}</button>
        {restartAt && (
          <button className="outline" value="restart">
            重启并应用…
          </button>
        )}
      </div>
    </form>
  )
}

export function Hardware(props: Props) {
  return props.token ? (
    <Panel key={props.token} {...props} />
  ) : (
    <div className="hw-empty">请先启动并连接设备</div>
  )
}

function Panel({ token, readings, refreshHardware, hardwareError, xring, restartAt, restarting }: Props) {
  const [draft, setDraft] = useState<Reading>()
  const [restartLevel, setRestartLevel] = useState<number>()
  const [revision, setRevision] = useState(0)
  const [choice, setChoice] = useState('')
  const [busy, setBusy] = useState(false)
  const [note, setNote] = useState('')
  const [error, setError] = useState('')
  const alive = useRef(true)
  const selected = choice || readings[0]?.type
  const current = readings.find((r) => r.type === selected)
  const row = draft ?? current
  const battery = selected === 'battery_level' || selected === 'battery'
  const power = readings.find((r) => r.type === 'power')

  async function run(action: () => Promise<string>) {
    setBusy(true)
    setNote('')
    setError('')
    try {
      setNote(await action())
    } catch (err) {
      setError(String(err))
    } finally {
      setBusy(false)
    }
  }

  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])
  function write(input: Reading, value: unknown) {
    void run(async () => {
      await invoke('hardware_write', { token, input: { type: input.type, value } })
      if (!alive.current) return ''
      const rows = await refreshHardware()
      const result = rows.find((r) => r.type === input.type)
      if (input.type === 'battery_level' && result?.value !== value)
        throw new Error('请求电量 ' + value + '%，模拟电池回读为 ' + (result ? result.value + '%' : '未知'))
      if (input.type === selected) setDraft(undefined)
      return battery ? '模拟电池已更新 · ' + batteryLabel(rows) : '硬件输入已更新'
    })
  }

  const sources = [
    ...readings.filter((r) => r.type !== 'power').map((r) => r.type),
    'time',
    ...(xring ? ['crown'] : []),
  ]
  function choose(key: string) {
    setDraft(undefined)
    setRestartLevel(undefined)
    setChoice(key)
    setNote('')
    setError('')
  }
  return (
    <div className="vl-hardware">
      <nav aria-label="模拟输入">
        {sources.map((key) => {
          const [label, Icon] = peripherals[key]
          return (
            <button key={key} aria-current={key === selected} disabled={busy} onClick={() => choose(key)}>
              <Icon size={15} />
              {label}
            </button>
          )
        })}
      </nav>
      <section>
        <header>
          <Picker
            className="section-picker"
            label="模拟输入"
            value={selected}
            disabled={busy}
            onChange={choose}
            options={sources.map((value) => {
              const [label, Icon] = peripherals[value]
              return { value, label, icon: <Icon /> }
            })}
          />
          <strong>{selected ? peripherals[selected][0] : '硬件模拟'}</strong>
          {current?.samples != null && <span>外设采样 {current.samples.toLocaleString()} 次</span>}
          <button
            className="icon"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                await refreshHardware()
                setDraft(undefined)
                setRevision((n) => n + 1)
                return ''
              })
            }
            aria-label={draft ? '放弃编辑并重新读取' : '刷新硬件读数'}
          >
            <RefreshCw size={14} />
          </button>
        </header>
        {battery && (
          <div className="hw-battery">
            <strong>{hardwareError ? '电池读数不可用' : '当前输入　' + batteryLabel(readings)}</strong>
            <small>设备根据采样和充放电状态估算电量，表盘读数可能不同。</small>
            {selected === 'battery_level' && (
              <small>调高电量时可接入电源。测试开机读数可选「重启并应用」。</small>
            )}
          </div>
        )}
        <fieldset
          disabled={busy || restarting || restartLevel != null}
          onInput={() => {
            if (row && !draft) setDraft(row)
            setNote('')
          }}
        >
          {row && (
            <Sensor
              key={revision + row.type + (row.type === 'gnss' ? '' : JSON.stringify(row.value))}
              row={row}
              restartAt={selected === 'battery_level' ? setRestartLevel : undefined}
              write={(value) => write(row, value)}
            />
          )}
          {power && battery && (
            <div className="hw-power">
              <Sensor row={power} write={(value) => write(power, value)} />
            </div>
          )}
          {selected === 'time' && <DeviceClock token={token} />}
          {selected === 'crown' && (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                const counts = Number(new FormData(e.currentTarget).get('counts'))
                void run(async () => {
                  await invoke('crown_raw', { token, counts })
                  return '已写入表冠位移 · ' + counts
                })
              }}
            >
              <label>
                <span>光学传感器原始位移 · ±1 至 ±2046</span>
                <input type="number" required name="counts" min={-2046} max={2046} defaultValue={1} />
              </label>
              <div className="hw-actions">
                <button className="primary">写入位移</button>
              </div>
            </form>
          )}
        </fieldset>
        {restartLevel != null && (
          <div className="hw-confirm">
            <p>重启将断开当前调试会话，并在启动时写入 {restartLevel}% 模拟电量。</p>
            <div className="hw-actions">
              <button onClick={() => setRestartLevel(undefined)}>取消</button>
              <button
                className="primary"
                onClick={() => {
                  setRestartLevel(undefined)
                  restartAt(restartLevel)
                }}
              >
                确认重启
              </button>
            </div>
          </div>
        )}
        <div className="hw-feedback" role="status">
          {busy ? '正在处理…' : note}
          {(error || hardwareError) && <span>{error || hardwareError}</span>}
        </div>
      </section>
    </div>
  )
}
