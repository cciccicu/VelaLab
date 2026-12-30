import { useEffect, useState, type ReactNode } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Picker } from './Picker'

export interface Peripherals {
  display: boolean
  haptic: boolean
  optical: string | null
  audio: boolean
}

type Display = {
  kind: 'display'
  visible: boolean
  idle: boolean
  reset_low: boolean
  brightness: number | null
  brightness_bits: number | null
  composed: number
  transfer:
    | {
        Lcdc: {
          sleeping: boolean
          display_on: boolean
          frame_busy: boolean
          te_enabled: boolean
          te_pulses: number
          starts: number
          done: number
          busy_rejections: number
          panel_resets: number
          pixels: number
          x?: number
          y?: number
          width?: number
          height?: number
        }
      }
    | {
        Dpu: {
          panel_power: boolean
          panel_valid_frame: boolean
          panel_hbm_mode: number
          panel_hbm_level: number
          frame_submits: number
          frame_errors: number
          dsi_packets: number
        }
      }
}

type Haptic = {
  kind: 'haptic'
  active: boolean
  effects: number
  completed: number
  stopped: number
  errors: number
  last: {
    wave: number
    gain: number
    start_us: number
    duration_us: number | null
    elapsed_us: number
  } | null
  last_error: { reason: string; wave: number; time_us: number } | null
}

type Optical = {
  kind: 'optical'
  chip: string
  enabled: boolean
  channels: { slot: number; rx: number; divider: number }[]
  threshold: number
  words: number
  capacity_words: number
  submitted: number
  read_bytes: number
  discarded_bytes: number
  overruns: number
  signal_samples: number
  signal_rate: number
}

type Pcm = { rate?: number; channels?: number; bits?: number }
type Stream = Pcm & { active: boolean; frames: number }
type Output = Stream & { capture: boolean; first: number; next: number; epoch: number }
type Audio = {
  kind: 'audio'
  microphone: Stream & {
    queue: Pcm & { frames: number; free_bytes: number; mismatch: boolean }
    consumed: number
    discarded: number
    silence: number
  }
  playback: Output
  speaker: Output | null
}

type Status = Display | Haptic | Optical | Audio
type Props = {
  token: string
  active: boolean
  source: string
  revision: number
  run: (action: () => Promise<string>) => void
}

export function Peripheral({ source, token, active, revision, run }: Props) {
  const [status, setStatus] = useState<Status>()
  const [error, setError] = useState('')
  useEffect(() => {
    if (!active) return
    let live = true
    let timer: number
    async function read() {
      try {
        const next = await invoke<Status>('hardware_status', { token, source })
        if (!live) return
        setStatus(next)
        setError('')
      } catch (e) {
        if (live) setError(String(e))
      }
      if (live) timer = window.setTimeout(read, 1500)
    }
    void read()
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [active, revision, source, token])

  return (
    <div className="hw-peripheral">
      {error && (
        <div className="error-line" role="alert">
          读取外设失败 · {error}
        </div>
      )}
      {!status && !error && <p>正在读取…</p>}
      <fieldset disabled={!!error}>
        {status?.kind === 'display' && <DisplayState display={status} />}
        {status?.kind === 'haptic' && <HapticState haptic={status} />}
        {status?.kind === 'optical' && <OpticalInput optical={status} token={token} run={run} />}
        {status?.kind === 'audio' && <AudioTools audio={status} token={token} run={run} />}
      </fieldset>
    </div>
  )
}

function Metrics({ rows }: { rows: Record<string, ReactNode> }) {
  return (
    <dl className="hw-metrics">
      {Object.entries(rows).map(([label, value]) => (
        <div key={label}>
          <dt>{label}</dt>
          <dd>{typeof value === 'number' ? value.toLocaleString() : value}</dd>
        </div>
      ))}
    </dl>
  )
}

function DisplayState({ display: d }: { display: Display }) {
  const lcd = 'Lcdc' in d.transfer && d.transfer.Lcdc
  const dpu = 'Dpu' in d.transfer && d.transfer.Dpu
  return (
    <>
      <Metrics
        rows={{
          面板: d.visible ? '可见' : '不可见',
          空闲模式: d.idle ? '开启' : '关闭',
          复位信号: d.reset_low ? '低电平' : '高电平',
          亮度码:
            d.brightness == null
              ? '未知'
              : d.brightness + (d.brightness_bits ? ' · ' + d.brightness_bits + ' 位' : ''),
          合成帧数: d.composed,
        }}
      />
      {lcd && (
        <>
          <h4>显示控制器 · LCDC</h4>
          <Metrics
            rows={{
              屏幕: lcd.display_on ? '开启' : '关闭',
              休眠: lcd.sleeping ? '是' : '否',
              传输: lcd.frame_busy ? '忙碌' : '空闲',
              开始次数: lcd.starts,
              完成次数: lcd.done,
              忙时拒绝: lcd.busy_rejections,
              面板复位: lcd.panel_resets,
              'TE 脉冲': lcd.te_enabled ? lcd.te_pulses : '关闭',
              传输像素: lcd.pixels,
            }}
          />
          {lcd.width != null && (
            <p>
              最近区域　({lcd.x}, {lcd.y})　{lcd.width} × {lcd.height}
            </p>
          )}
        </>
      )}
      {dpu && (
        <>
          <h4>显示处理器 · DPU</h4>
          <Metrics
            rows={{
              面板供电: dpu.panel_power ? '开启' : '关闭',
              有效帧: dpu.panel_valid_frame ? '有' : '无',
              提交帧数: dpu.frame_submits,
              错误帧数: dpu.frame_errors,
              'DSI 包': dpu.dsi_packets,
              '高亮模式 / 等级': dpu.panel_hbm_mode + ' / ' + dpu.panel_hbm_level,
            }}
          />
        </>
      )}
    </>
  )
}

function HapticState({ haptic: h }: { haptic: Haptic }) {
  const last = h.last
  const rejected = h.last_error
  return (
    <>
      <Metrics
        rows={{
          状态: h.active ? '振动中' : '空闲',
          触发: h.effects,
          完成: h.completed,
          提前停止: h.stopped,
          拒绝: h.errors,
        }}
      />
      {!last ? (
        <p>尚未触发振动</p>
      ) : (
        <>
          <h4>最近振动</h4>
          <Metrics
            rows={{
              波形编号: last.wave,
              增益: last.gain,
              标称时长: last.duration_us == null ? '持续循环' : last.duration_us / 1000 + ' ms',
              已执行: last.elapsed_us / 1000 + ' ms',
              设备起始时间: last.start_us / 1000 + ' ms',
            }}
          />
        </>
      )}
      {rejected && (
        <p className="bad">
          最近拒绝 · {rejected.time_us / 1000} ms · 波形 {rejected.wave} · {rejected.reason}
        </p>
      )}
    </>
  )
}

type Actions = Pick<Props, 'token' | 'run'>

function OpticalInput({ optical: o, token, run }: Actions & { optical: Optical }) {
  const [mode, setMode] = useState<'signal' | 'enqueue'>('signal')
  const [samples, setSamples] = useState({ signal: '', enqueue: '' })
  const [rate, setRate] = useState('25')
  const raw = mode === 'enqueue'
  const playing = o.signal_samples > 0
  return (
    <>
      <div className="hw-line">
        <b>
          {o.chip.toUpperCase()} · {o.enabled ? '转换中' : '未启用转换'}
        </b>
        <span>
          {playing
            ? '循环输入 · ' + o.signal_rate + ' Hz · ' + o.signal_samples + ' 个样本'
            : '未启用循环输入'}
        </span>
      </div>
      <form
        onSubmit={(event) => {
          event.preventDefault()
          const data = new FormData(event.currentTarget)
          run(async () => {
            const words = String(data.get('words'))
              .trim()
              .split(/[\s,，]+/)
              .map((v) => {
                if (!/^(?:\d+|0x[\da-f]+)$/i.test(v) || Number(v) > (raw ? 0xffffffff : 0xffffff))
                  throw new Error(raw ? '请填写 32 位无符号转换字' : '请填写 24 位无符号 ADC 计数')
                return Number(v)
              })
            const input = raw
              ? { action: mode, words }
              : { action: mode, rate: Number(data.get('rate')), samples: words }
            await invoke('hardware_optical', { token, input })
            return raw ? '已提交 ' + words.length + ' 个转换字' : '已设置循环输入'
          })
        }}
      >
        <div className="hw-actions">
          <Picker
            label="输入方式"
            value={mode}
            options={[
              { value: 'signal', label: '循环信号' },
              { value: 'enqueue', label: '原始采样' },
            ]}
            onChange={setMode}
          />
          {!raw && (
            <label className="hw-rate">
              <span>频率 (Hz)</span>
              <input
                type="number"
                name="rate"
                min={1}
                value={rate}
                onChange={(e) => setRate(e.target.value)}
                required
              />
            </label>
          )}
        </div>
        <label className="hw-words">
          <span>{raw ? '32 位转换字，包含时隙和接收器标记' : '24 位 ADC 计数，芯片自动添加通道标记'}</span>
          <textarea
            value={samples[mode]}
            onChange={(e) => setSamples({ ...samples, [mode]: e.target.value })}
            name="words"
            required
            spellCheck={false}
            placeholder={raw ? '以空格或逗号分隔，可用 0x 十六进制' : '例如 12000 12200 12400 12200'}
          />
        </label>
        <div className="hw-actions">
          <button className="primary" disabled={raw && (playing || !o.enabled)}>
            {raw ? '提交采样' : playing ? '更新循环' : '开始循环'}
          </button>
          {playing && (
            <button
              type="button"
              onClick={() =>
                run(async () => {
                  await invoke('hardware_optical', { token, input: { action: 'clear' } })
                  return '已停止循环，保留队列中的采样'
                })
              }
            >
              停止循环
            </button>
          )}
        </div>
        {raw && (playing || !o.enabled) && (
          <p>{playing ? '先停止循环再提交原始采样。' : '固件尚未启用转换。'}</p>
        )}
      </form>
      <h4>采样队列</h4>
      <Metrics
        rows={{
          缓存字数: o.words + ' / ' + o.capacity_words,
          中断水位: o.threshold,
          已入队字数: o.submitted,
          已读字节: o.read_bytes,
          丢弃字节: o.discarded_bytes,
          溢出次数: o.overruns,
        }}
      />
      {o.channels.length > 0 && (
        <table>
          <thead>
            <tr>
              <th>时隙</th>
              <th>接收器</th>
              <th>分频系数</th>
            </tr>
          </thead>
          <tbody>
            {o.channels.map((c, i) => (
              <tr key={i}>
                <td>{c.slot}</td>
                <td>{c.rx}</td>
                <td>{c.divider}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  )
}

function format(stream: Pcm) {
  return stream.rate
    ? stream.rate + ' Hz · ' + stream.channels + ' 声道 · ' + stream.bits + ' 位'
    : '格式未确定'
}

function AudioTools({ audio, token, run }: Actions & { audio: Audio }) {
  const mic = audio.microphone
  const q = mic.queue
  function send(input: object) {
    run(() => invoke<string>('hardware_audio', { token, input }))
  }
  function output(name: string, port: string, out: Output) {
    return (
      <>
        <h4>
          {name} · {out.active ? '播放中' : '未播放'}
        </h4>
        <div className="hw-line">
          <span>{format(out)}</span>
          <span>{out.frames.toLocaleString()} 帧</span>
        </div>
        <Metrics
          rows={{
            捕获: out.capture ? '进行中' : '已关闭',
            当前窗口: out.epoch,
            保留帧数: out.next - out.first,
            已覆盖帧数: out.first,
          }}
        />
        <div className="hw-actions">
          <button
            className="outline"
            onClick={() => send({ action: 'capture', port, enabled: !out.capture })}
          >
            {out.capture ? '停止捕获' : out.next ? '重新捕获' : '开始捕获'}
          </button>
          <button onClick={() => send({ action: 'export', port })} disabled={out.next === out.first}>
            另存为 WAV…
          </button>
        </div>
      </>
    )
  }
  return (
    <>
      <div className="hw-line">
        <b>麦克风 · {mic.active ? '录音中' : '未录音'}</b>
        <span>{format(mic)}</span>
      </div>
      <p>输入队列 · {q.frames ? format(q) + ' · ' + q.frames.toLocaleString() + ' 帧' : '空'}</p>
      <Metrics
        rows={{
          可用字节: q.free_bytes,
          已读取帧数: mic.consumed,
          丢弃帧数: mic.discarded,
          补静音帧数: mic.silence,
        }}
      />
      {q.mismatch && (
        <p className="bad">输入与录音格式不同，设备正在接收静音。请清空队列后换用匹配的文件。</p>
      )}
      <div className="hw-actions">
        <button className="primary" onClick={() => send({ action: 'feed' })}>
          从 WAV 输入…
        </button>
        <button disabled={!q.frames} onClick={() => send({ action: 'clear' })}>
          清空队列
        </button>
      </div>
      <p>支持 16、24、32 位整数 PCM。文件须能一次入队，不会重采样。</p>
      {output('内置输出', 'internal_dac', audio.playback)}
      {audio.speaker && output('扬声器', 'speaker_i2s', audio.speaker)}
      <p>停止捕获后可保存保留的帧。重新捕获将替换该端口的记录。</p>
    </>
  )
}
