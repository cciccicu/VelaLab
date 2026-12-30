import { useState } from 'react'
import { Picker } from '../Picker'
import { clock, type PhoneEvent, type Reply } from './common'

const services = { System: '系统', Weather: '天气', Notification: '通知' }

function code(n: number | null, labels: string[]) {
  return n === null ? '未上报' : (labels[n] ?? String(n))
}
function flag(n: number | null) {
  return code(n, ['不支持', '开', '关'])
}
function state(v: boolean | null) {
  return v === null ? '未上报' : v ? '是' : '否'
}
function time(t: { hour: number; minute: number } | null) {
  return t ? [t.hour, t.minute].map((n) => String(n).padStart(2, '0')).join(':') : '未上报'
}

export function describe(reply: Reply): string {
  if (reply === 'Empty') return '无附带数据'
  if (reply === 'Data') return '收到未解析的数据'
  if ('ErrorCode' in reply) return '设备返回码 ' + reply.ErrorCode
  if ('WeatherConfig' in reply) {
    const { unit, alerts } = reply.WeatherConfig
    return '温标 ' + code(unit, ['未指定', '摄氏', '华氏']) + ' · 预警 ' + flag(alerts)
  }
  if ('Cities' in reply) return '天气地点 ' + reply.Cities.length + ' 个'
  const r = reply.System
  if ('Battery' in r)
    return (
      '电量 ' + r.Battery.percent + '% · ' + code(r.Battery.charging, ['未知', '充电中', '未充电', '已充满'])
    )
  if ('Status' in r) {
    const { battery, charging, wearing, sleeping } = r.Status
    return [
      battery !== null && '电量 ' + battery + '%',
      '充电 ' + state(charging),
      '佩戴 ' + state(wearing),
      '睡眠 ' + state(sleeping),
    ]
      .filter(Boolean)
      .join(' · ')
  }
  if ('Changed' in r) {
    const { charging, wearing, sleeping } = r.Changed
    return [
      '状态变化',
      charging !== null && '充电 ' + code(charging, ['未知', '开始', '停止', '完成']),
      wearing !== null && code(wearing, ['未知', '戴上', '取下']),
      sleeping !== null && code(sleeping, ['未知', '入睡', '醒来']),
    ]
      .filter(Boolean)
      .join(' · ')
  }
  if ('Wearing' in r) return '佩戴状态 ' + code(r.Wearing, ['未知', '已佩戴', '未佩戴'])
  if ('Storage' in r) return '存储已用 / 总量 ' + r.Storage.used + ' / ' + r.Storage.total + '（固件原值）'
  if ('Preferences' in r) {
    const p = r.Preferences
    const n = p.notification
    return [
      '同步勿扰 ' + state(p.sync_dnd),
      '断连提醒 ' + state(p.disconnect_alert),
      '佩戴模式 ' + (p.wear_mode ?? '未上报'),
      n && '亮屏 ' + flag(n.auto_screen),
      n && '仅锁屏 ' + flag(n.only_lockscreen),
      n && '仅佩戴 ' + flag(n.only_wear),
    ]
      .filter(Boolean)
      .join(' · ')
  }
  if ('Timing' in r) {
    const t = r.Timing
    return (
      '勿扰模式 ' +
      t.mode +
      ' · ' +
      time(t.start) +
      ' 至 ' +
      time(t.end) +
      ' · 重复日掩码 ' +
      (t.repeat_days ?? '未上报')
    )
  }
  if ('AppLayout' in r) {
    const names: Record<number, string> = { 1: '列表', 2: '网格', 4: '带文字网格' }
    return (
      '应用布局 ' +
      (names[r.AppLayout.layout] ?? r.AppLayout.layout) +
      ' · 支持位 ' +
      (r.AppLayout.supported ?? '未上报')
    )
  }
  if ('AppOrder' in r) return '应用顺序 ' + r.AppOrder.length + ' 项'
  if ('Vibration' in r) return '振动设置 ' + r.Vibration.length + ' 项'
  if ('Sports' in r)
    return '运动项目 ' + r.Sports.items.length + ' 项 · 快捷项目 ' + (r.Sports.shortcut ?? '未上报')
  return '列表超长，设备返回 ' + r.ListTooLong.count + ' 项'
}

export function EventRow({ event }: { event: PhoneEvent }) {
  const { time, cursor, service, command, link, reply } = event
  const [expanded, setExpanded] = useState(false)
  return (
    <details className="phone-event" onToggle={(e) => setExpanded(e.currentTarget.open)}>
      <summary>
        <small title={time}>
          {clock(time)} · #{cursor.sequence} · 连接 {link} · {services[service]} {command}
        </small>
        <div>{describe(reply)}</div>
      </summary>
      {expanded && <pre>{JSON.stringify(reply, null, 2)}</pre>}
    </details>
  )
}

export function Records({ events, missed }: { events: PhoneEvent[]; missed: number }) {
  const [service, setService] = useState('')
  const shown = events.filter((e) => !service || e.service === service).reverse()
  return (
    <div className="phone-scroll">
      <div className="phone-block">
        <div className="phone-row">
          <Picker
            label="服务"
            value={service}
            options={[
              { value: '', label: '全部服务' },
              ...Object.entries(services).map(([value, label]) => ({ value, label })),
            ]}
            onChange={setService}
          />
          <small>
            最近 {shown.length} 条{missed > 0 && ' · 已缺失 ' + missed + ' 条'}
          </small>
        </div>
        <small>设备回包与主动上报按时间倒序排列，不能逐条对应入队操作。展开查看原始字段。</small>
        {shown.map((event) => (
          <EventRow key={event.cursor.sequence} event={event} />
        ))}
        {!shown.length && <div className="phone-empty">暂无设备上报</div>}
      </div>
    </div>
  )
}
