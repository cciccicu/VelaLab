import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { CalendarDays, ChevronLeft, ChevronRight, RefreshCw } from 'lucide-react'
import { usePopup } from './usePopup'

function localTime(date = new Date()) {
  return new Date(+date - date.getTimezoneOffset() * 60_000).toISOString().slice(0, 19).replace('T', ' ')
}

export function DeviceClock({ token }: { token: string }) {
  const [time, setTime] = useState(() => localTime())
  const [month, setMonth] = useState(() => new Date())
  const [sending, setSending] = useState(false)
  const [note, setNote] = useState('')
  const [error, setError] = useState('')
  const popup = usePopup('end')
  const y = month.getFullYear()
  const m = month.getMonth()
  const start = (new Date(y, m, 1).getDay() + 6) % 7
  const count = new Date(y, m + 1, 0).getDate()
  const today = localTime().slice(0, 10)

  async function sync(value: string | null) {
    setSending(true)
    setNote('')
    setError('')
    try {
      const result = await invoke<string>('device_time', { token, value })
      setNote('校时请求已入队 · ' + result)
      if (!value) setTime(localTime())
    } catch (e) {
      setError(String(e))
    } finally {
      setSending(false)
    }
  }

  function pick(day: string) {
    const clock = time.trim().split(/[ T]/).at(-1)!
    setTime(day + ' ' + (clock.includes(':') ? clock : localTime().slice(11)))
    popup.close()
  }

  return (
    <div className="device-clock">
      <div className="clock-input">
        <input
          aria-label="本地日期和时间"
          value={time}
          placeholder="年-月-日 时:分:秒"
          disabled={sending}
          onChange={(e) => setTime(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
              e.preventDefault()
              if (time.trim()) void sync(time.trim())
            }
          }}
        />
        <button
          ref={popup.trigger}
          type="button"
          className="icon"
          aria-label="选择日期"
          aria-expanded={popup.open}
          disabled={sending}
          onKeyDown={popup.keyDown}
          onClick={() => {
            const date = new Date(time.slice(0, 10) + 'T12:00')
            setMonth(Number.isNaN(+date) ? new Date() : date)
            popup.setOpen(!popup.open)
          }}
        >
          <CalendarDays />
        </button>
        {popup.open && (
          <div
            className="popup calendar"
            popover="manual"
            ref={popup.panel}
            onKeyDown={(e) => {
              if (e.key === 'Escape') popup.keyDown(e)
            }}
          >
            <div className="calendar-head">
              <button
                type="button"
                className="icon"
                aria-label="上个月"
                onClick={() => setMonth(new Date(y, m - 1, 1))}
              >
                <ChevronLeft />
              </button>
              <strong>
                {y} 年 {m + 1} 月
              </strong>
              <button
                type="button"
                className="icon"
                aria-label="下个月"
                onClick={() => setMonth(new Date(y, m + 1, 1))}
              >
                <ChevronRight />
              </button>
            </div>
            <div className="calendar-grid">
              {Array.from('一二三四五六日', (day) => (
                <small key={day}>{day}</small>
              ))}
              {Array.from({ length: count }, (_, i) => {
                const date = localTime(new Date(y, m, i + 1, 12)).slice(0, 10)
                return (
                  <button
                    type="button"
                    key={date}
                    aria-label={date}
                    aria-current={date === today ? 'date' : undefined}
                    aria-pressed={time.startsWith(date)}
                    style={i === 0 ? { gridColumnStart: start + 1 } : undefined}
                    onClick={() => pick(date)}
                  >
                    {i + 1}
                  </button>
                )
              })}
            </div>
            <button type="button" className="calendar-today" onClick={() => pick(today)}>
              今天
            </button>
          </div>
        )}
      </div>
      <div className="row">
        <button
          type="button"
          className="primary"
          disabled={sending || !time.trim()}
          onClick={() => void sync(time.trim())}
        >
          设置时间
        </button>
        <button type="button" disabled={sending} onClick={() => void sync(null)}>
          <RefreshCw />
          同步电脑时间
        </button>
      </div>
      {note && <small role="status">{note}</small>}
      {error && <div className="error-line">{error}</div>}
    </div>
  )
}
