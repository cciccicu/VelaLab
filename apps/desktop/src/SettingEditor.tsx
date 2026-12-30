import { useState } from 'react'
import { Picker } from './Picker'
import { choices, isSide, minutesText, type Entry, type TimeWindow, type Value } from './systemSettings'

function localMinutes(text: string) {
  const clock = /^([01]?\d|2[0-3]):([0-5]\d)$/.exec(text.trim())
  return clock ? Number(clock[1]) * 60 + Number(clock[2]) : undefined
}

type EditProps = {
  label: string
  disabled: boolean
  save: (value: Value) => void
}

function WindowField({ label, disabled, value, save }: EditProps & { value: TimeWindow | null }) {
  const [start, setStart] = useState(value ? minutesText(value.start_minute) : '')
  const [end, setEnd] = useState(value ? minutesText(value.end_minute) : '')
  const a = localMinutes(start)
  const b = localMinutes(end)
  const valid = a != null && b != null && a !== b
  const changed = a !== value?.start_minute || b !== value?.end_minute
  function apply() {
    if (valid && changed) save({ start_minute: a, end_minute: b })
  }
  return (
    <div className="window-editor">
      <div
        className="row"
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
            e.preventDefault()
            apply()
          }
        }}
      >
        <input
          aria-label={label + '开始'}
          value={start}
          placeholder="时:分"
          disabled={disabled}
          onChange={(e) => setStart(e.target.value)}
        />
        <span>{valid && b < a ? '至次日' : '至'}</span>
        <input
          aria-label={label + '结束'}
          value={end}
          placeholder="时:分"
          disabled={disabled}
          onChange={(e) => setEnd(e.target.value)}
        />
        <button type="button" className="outline" disabled={disabled || !valid || !changed} onClick={apply}>
          应用
        </button>
      </div>
      {!valid && (
        <small>{a != null && b != null ? '开始与结束时间不能相同' : '按 24 小时制填写，如 08:30'}</small>
      )}
    </div>
  )
}

type BrightnessProps = EditProps & { min: number; max: number; value: number }

function BrightnessField({ label, value, min, max, disabled, save }: BrightnessProps) {
  const [level, setLevel] = useState(String(value))
  const n = Number(level)
  const valid = Number.isInteger(n) && n >= min && n <= max
  return (
    <div className="row brightness-editor">
      <input
        type="range"
        aria-label={label}
        min={min}
        max={max}
        disabled={disabled}
        value={valid ? n : value}
        onChange={(e) => setLevel(e.target.value)}
      />
      <input
        aria-label={label + '数值'}
        inputMode="numeric"
        value={level}
        disabled={disabled}
        aria-invalid={!valid}
        onChange={(e) => setLevel(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
            e.preventDefault()
            if (valid && n !== value) save(n)
          }
        }}
      />
      <button
        type="button"
        className="outline"
        disabled={disabled || !valid || n === value}
        onClick={() => save(n)}
      >
        应用
      </button>
    </div>
  )
}

export function SettingEditor({ entry, value, ...props }: EditProps & { entry: Entry; value: Value | null }) {
  const { values } = entry
  const { label, disabled, save } = props
  if (values === 'LocalTimeWindow')
    return <WindowField {...props} value={typeof value === 'object' ? value : null} />
  if (typeof value === 'boolean' && !isSide(entry))
    return (
      <input
        type="checkbox"
        role="switch"
        aria-label={label}
        checked={value}
        disabled={disabled}
        onChange={(e) => save(e.target.checked)}
      />
    )
  if (typeof values === 'object' && 'Brightness' in values && typeof value === 'number')
    return <BrightnessField {...props} {...values.Brightness} value={value} />
  if (value == null) return <small>未设置</small>
  return (
    <Picker
      label={label}
      value={String(value)}
      disabled={disabled}
      options={choices(entry)}
      onChange={(next) => save(isSide(entry) ? next === 'true' : next === 'automatic' ? next : Number(next))}
    />
  )
}
