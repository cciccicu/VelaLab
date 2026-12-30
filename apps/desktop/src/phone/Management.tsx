import { useEffect, useState } from 'react'
import { ArrowDown, ArrowUp } from 'lucide-react'
import { Picker } from '../Picker'
import type { App, Cursor, Panel, Queued } from './common'
import { EventRow } from './Records'

const queries = [
  { value: 'Battery', label: '电量和充电状态', command: 1 },
  { value: 'BasicStatus', label: '基本状态', command: 78 },
  { value: 'Wear', label: '佩戴状态', command: 93 },
  { value: 'Storage', label: '存储空间', command: 62 },
  { value: 'Preferences', label: '系统偏好', command: 14 },
  { value: 'Quiet', label: '勿扰模式', command: 22 },
  { value: 'AppLayout', label: '应用布局', command: 31 },
  { value: 'Vibration', label: '振动设置', command: 46 },
  { value: 'Sports', label: '运动项目', command: 39 },
  { value: 'DndSync', label: '勿扰同步', command: 14 },
  { value: 'Notifications', label: '通知条件', command: 14 },
]
const layouts = [
  { value: 'List', label: '列表' },
  { value: 'Grid', label: '网格' },
  { value: 'GridWithText', label: '带文字网格' },
]
const settings = [
  { value: 'AppLayout', label: '应用布局' },
  { value: 'Notifications', label: '通知条件' },
  { value: 'SyncDnd', label: '设备同步手机勿扰' },
  { value: 'PhoneDnd', label: '手机当前勿扰状态' },
]

function Preferences({ disabled, queue }: Panel) {
  const [item, setItem] = useState('AppLayout')
  const [layout, setLayout] = useState('List')
  const [wear, setWear] = useState('default')

  return (
    <form
      className="phone-block"
      onSubmit={(e) => {
        e.preventDefault()
        const data = new FormData(e.currentTarget)
        const value =
          item === 'Notifications'
            ? {
                auto_screen: data.has('screen'),
                only_lockscreen: data.has('locked'),
                only_wear: wear === 'default' ? null : wear === 'on',
              }
            : item === 'AppLayout'
              ? layout
              : data.has(item)
        void queue(settings.find((s) => s.value === item)!.label, 'configure', { setting: { [item]: value } })
      }}
    >
      <strong>从手机设置</strong>
      <div className="phone-row">
        <Picker label="设置项" options={settings} value={item} onChange={setItem} />
        {item === 'AppLayout' && (
          <Picker label="布局" options={layouts} value={layout} onChange={setLayout} />
        )}
        {(item === 'SyncDnd' || item === 'PhoneDnd') && (
          <label key={item}>
            <input type="checkbox" name={item} />
            开启
          </label>
        )}
      </div>
      {item === 'Notifications' && (
        <div className="phone-row">
          <label>
            <input type="checkbox" name="screen" />
            通知亮屏
          </label>
          <label>
            <input type="checkbox" name="locked" />
            仅手机锁屏时
          </label>
          <Picker
            label="佩戴条件"
            value={wear}
            onChange={setWear}
            options={[
              { value: 'default', label: '不发送佩戴条件' },
              { value: 'on', label: '仅佩戴时' },
              { value: 'off', label: '不限佩戴状态' },
            ]}
          />
        </div>
      )}
      <div className="phone-row">
        <button className="outline" disabled={disabled}>
          发送设置
        </button>
        <small>
          {item === 'PhoneDnd' ? '仅发送手机状态，不改设备勿扰计划。' : '表单为待发送值，修改后可重新查询。'}
        </small>
      </div>
    </form>
  )
}

function OrderEditor({
  apps,
  snapshot,
  disabled,
  apply,
}: {
  apps: App[]
  snapshot: Cursor
  disabled: boolean
  apply: (indices: number[]) => void
}) {
  const [order, setOrder] = useState(() => apps.map((_, i) => i))
  function neighbor(index: number, step: number) {
    const app = apps[order[index]]
    if (app.hidden || app.persist) return -1
    for (let i = index + step; i >= 0 && i < order.length; i += step) {
      const other = apps[order[i]]
      if (!other.persist && !other.hidden && app.in_more === other.in_more) return i
    }
    return -1
  }
  function move(i: number, j: number) {
    const next = [...order]
    next[i] = order[j]
    next[j] = order[i]
    setOrder(next)
  }
  return (
    <>
      <div className="phone-row">
        <button
          className="primary"
          disabled={disabled || order.every((value, i) => value === i)}
          onClick={() => apply(order)}
        >
          提交顺序
        </button>
        <small>列表 #{snapshot.sequence} · 提交后需重新查询</small>
      </div>
      {order.map((index, i) => {
        const app = apps[index]
        const prev = neighbor(i, -1)
        const next = neighbor(i, 1)
        return (
          <div className="phone-order" key={index}>
            <small>{i + 1}</small>
            <span title={app.id}>{app.name || app.id}</span>
            <small>
              {[app.hidden && '隐藏', app.persist && '固定', app.in_more && '更多']
                .filter(Boolean)
                .join(' · ')}
            </small>
            <button
              className="icon"
              aria-label={'上移' + app.name}
              disabled={disabled || prev < 0}
              onClick={() => move(i, prev)}
            >
              <ArrowUp />
            </button>
            <button
              className="icon"
              aria-label={'下移' + app.name}
              disabled={disabled || next < 0}
              onClick={() => move(i, next)}
            >
              <ArrowDown />
            </button>
          </div>
        )
      })}
    </>
  )
}

export function Management(props: Panel & { connected: boolean }) {
  const { events, queue, disabled, connected } = props
  const [query, setQuery] = useState(queries[0])
  const [requested, setRequested] = useState<Queued>()
  useEffect(() => {
    if (!connected) setRequested(undefined)
  }, [connected])
  const latest = events.findLast((e) => e.service === 'System' && e.command === query.command)
  // Only a fresh list from this connection can be used for a reorder.
  // Command 30 may also carry an AppOrder, but it is not the queried list.
  const list =
    requested &&
    events.at(-1)?.link === requested.link &&
    events.findLast(
      (e) =>
        e.link === requested.link &&
        e.service === 'System' &&
        e.command === 29 &&
        e.cursor.sequence > requested.before.sequence,
    )
  const apps =
    list &&
    typeof list.reply === 'object' &&
    'System' in list.reply &&
    'AppOrder' in list.reply.System &&
    list.reply.System.AppOrder
  return (
    <div className="phone-groups">
      <section className="phone-block">
        <strong>查询设备</strong>
        <div className="phone-row">
          <Picker
            label="查询项目"
            value={query.value}
            options={queries}
            onChange={(v) => setQuery(queries.find((q) => q.value === v)!)}
          />
          <button
            disabled={disabled}
            className="primary"
            onClick={() => void queue('查询' + query.label, 'query', { query: query.value })}
          >
            查询
          </button>
        </div>
        <small>同一命令的最近上报，部分项目共用系统偏好命令。</small>
        {latest ? <EventRow event={latest} /> : <small>暂无上报</small>}
      </section>
      <Preferences {...props} />
      <section className="phone-block">
        <div className="phone-row">
          <strong>应用顺序</strong>
          <button
            className="outline"
            disabled={disabled}
            onClick={async () => {
              setRequested(undefined)
              setRequested(await queue('查询应用顺序', 'query', { query: 'AppOrder' }))
            }}
          >
            查询列表
          </button>
        </div>
        <small>固定和隐藏项保留原位，只能在同一分组内移动。</small>
        {list &&
          (apps && apps.length ? (
            <OrderEditor
              key={list.cursor.sequence}
              snapshot={list.cursor}
              apps={apps}
              disabled={disabled}
              apply={(indices) => {
                setRequested(undefined)
                void queue('调整应用顺序', 'reorder', { snapshot: list.cursor, indices })
              }}
            />
          ) : (
            <EventRow event={list} />
          ))}
      </section>
    </div>
  )
}
