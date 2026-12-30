import { useRef, useState } from 'react'
import { Plus, X } from 'lucide-react'
import { Picker } from '../Picker'
import { timestamp, type City, type Panel } from './common'
import { EventRow } from './Records'

const reports = [
  { value: 'Current', label: '实况' },
  { value: 'Daily', label: '逐日预报' },
  { value: 'Hourly', label: '逐小时预报' },
]

function NumberField({
  label,
  name,
  value,
  min = 0,
  max,
}: {
  label: string
  name: string
  value?: number
  min?: number
  max: number
}) {
  return (
    <label>
      {label}
      <input
        type="number"
        name={name}
        min={min}
        max={max}
        required={value !== undefined}
        defaultValue={value}
        placeholder="选填"
      />
    </label>
  )
}

function AirFields({ prefix }: { prefix: string }) {
  return (
    <>
      <NumberField name={prefix + 'aqi'} label="空气质量指数" value={42} max={65535} />
      <label>
        空气质量描述
        <input name={prefix + 'air'} defaultValue="优" />
      </label>
    </>
  )
}

function WindFields({ prefix }: { prefix: string }) {
  return (
    <>
      <NumberField name={prefix + 'direction'} label="风向 (°)" value={90} max={359} />
      <NumberField name={prefix + 'speed'} label="风力 (级)" value={3} max={17} />
    </>
  )
}

function Current() {
  return (
    <div className="phone-form">
      <NumberField name="condition" label="天气代码" value={0} max={33} />
      <NumberField name="celsius" label="温度 (°C)" value={24} min={-128} max={127} />
      <NumberField name="humidity" label="湿度 (%)" value={63} max={100} />
      <NumberField name="uv" label="紫外线指数" value={3} max={255} />
      <NumberField name="pressure" label="气压 (Pa)" min={1} max={150000} />
      <WindFields prefix="" />
      <AirFields prefix="" />
    </div>
  )
}

function ForecastRow({ prefix, title, remove }: { prefix: string; title: string; remove?: () => void }) {
  const [wind, setWind] = useState(false)
  const [sun, setSun] = useState(false)
  return (
    <div className="phone-block phone-forecast">
      <div className="phone-row">
        <strong>{title}</strong>
        <label>
          <input type="checkbox" checked={wind} onChange={(e) => setWind(e.target.checked)} />
          风力
        </label>
        <label>
          <input type="checkbox" checked={sun} onChange={(e) => setSun(e.target.checked)} />
          日出日落
        </label>
        <div className="spacer" />
        <button
          type="button"
          disabled={!remove}
          className="icon"
          aria-label={'移除' + title}
          onClick={remove}
        >
          <X />
        </button>
      </div>
      <div className="phone-form">
        <NumberField name={prefix + 'low'} label="最低温 (°C)" value={18} min={-128} max={127} />
        <NumberField name={prefix + 'high'} label="最高温 (°C)" value={28} min={-128} max={127} />
        <NumberField name={prefix + 'from'} label="起始天气代码" value={0} max={33} />
        <NumberField name={prefix + 'to'} label="结束天气代码" value={0} max={33} />
        <AirFields prefix={prefix} />
        {wind && <WindFields prefix={prefix} />}
        {sun && (
          <>
            <label className="phone-wide">
              日出时间
              <input name={prefix + 'rise'} type="datetime-local" required />
            </label>
            <label className="phone-wide">
              日落时间
              <input name={prefix + 'set'} type="datetime-local" required />
            </label>
          </>
        )}
      </div>
    </div>
  )
}

function air(data: FormData, prefix: string) {
  return { index: Number(data.get(prefix + 'aqi')), label: data.get(prefix + 'air') }
}
function wind(data: FormData, prefix: string) {
  return {
    degrees: Number(data.get(prefix + 'direction')),
    beaufort: Number(data.get(prefix + 'speed')),
  }
}
function forecast(data: FormData, prefix: string) {
  return {
    low_c: Number(data.get(prefix + 'low')),
    high_c: Number(data.get(prefix + 'high')),
    condition_from: Number(data.get(prefix + 'from')),
    condition_to: Number(data.get(prefix + 'to')),
    air: air(data, prefix),
    wind: data.has(prefix + 'speed') ? wind(data, prefix) : null,
    sunlight: data.has(prefix + 'rise')
      ? [timestamp(String(data.get(prefix + 'rise'))), timestamp(String(data.get(prefix + 'set')))]
      : null,
  }
}

function Report({ disabled, queue, location }: Panel & { location: City }) {
  const [kind, setKind] = useState('Current')
  const [rows, setRows] = useState([0])
  const next = useRef(1)
  const limit = kind === 'Daily' ? 15 : 24
  const label = reports.find((r) => r.value === kind)!.label
  return (
    <form
      className="phone-block"
      onSubmit={(e) => {
        e.preventDefault()
        const data = new FormData(e.currentTarget)
        const report =
          kind === 'Current'
            ? {
                Current: {
                  condition: Number(data.get('condition')),
                  celsius: Number(data.get('celsius')),
                  relative_humidity: Number(data.get('humidity')),
                  uv_index: Number(data.get('uv')),
                  pressure_pa: data.get('pressure') ? Number(data.get('pressure')) : null,
                  air: air(data, ''),
                  wind: wind(data, ''),
                },
              }
            : { [kind]: rows.map((id) => forecast(data, id + '-')) }
        const weather = {
          ...location,
          report,
          city: data.get('city') || location.name,
          current_location: data.has('current'),
          published: timestamp(String(data.get('published'))),
        }
        void queue('发送' + label, 'weather', { weather })
      }}
    >
      <div className="phone-row">
        <strong>天气报告</strong>
        <Picker
          label="报告类型"
          value={kind}
          options={reports}
          onChange={(value) => {
            setKind(value)
            setRows([0])
          }}
        />
        <label>
          <input type="checkbox" name="current" defaultChecked />
          当前位置
        </label>
      </div>
      <div className="phone-form">
        <label>
          城市名
          <input name="city" placeholder={location.name || '默认使用地点名'} />
        </label>
        <label className="phone-wide">
          发布时间（留空为本机当前时间）
          <input name="published" type="datetime-local" step="1" />
        </label>
      </div>
      <small>天气代码范围 0–33，晴为 0，小雪为 14。温度统一按摄氏度发送。</small>
      {kind === 'Current' ? (
        <Current />
      ) : (
        rows.map((id, index) => (
          <ForecastRow
            key={kind + id}
            prefix={id + '-'}
            title={'第 ' + (index + 1) + (kind === 'Daily' ? ' 天' : ' 小时')}
            remove={rows.length > 1 ? () => setRows(rows.filter((n) => n !== id)) : undefined}
          />
        ))
      )}
      <div className="phone-row">
        <button
          className="primary"
          disabled={disabled || !location.name.trim() || !location.location_key.trim()}
        >
          发送{label}
        </button>
        {kind !== 'Current' && (
          <button
            type="button"
            disabled={rows.length >= limit}
            onClick={() => setRows([...rows, next.current++])}
          >
            <Plus />
            添加预报 ({rows.length}/{limit})
          </button>
        )}
      </div>
    </form>
  )
}

export function Weather(props: Panel) {
  const { events, disabled, queue } = props
  const [location, setLocation] = useState<City>({ name: '深圳', location_key: '101280601' })
  const [unit, setUnit] = useState('Celsius')
  const [alerts, setAlerts] = useState(false)
  const cities = events.findLast((e) => typeof e.reply === 'object' && 'Cities' in e.reply)
  const config = events.findLast((e) => typeof e.reply === 'object' && 'WeatherConfig' in e.reply)
  const missing = !location.location_key.trim() || !location.name.trim()
  return (
    <div className="phone-groups">
      <div className="phone-block">
        <div className="phone-row">
          <strong>天气地点</strong>
          <button className="outline" disabled={disabled} onClick={() => void queue('查询地点', 'cities')}>
            查询地点
          </button>
        </div>
        <div className="phone-form">
          <label>
            地点名
            <input
              value={location.name}
              onChange={(e) => setLocation({ ...location, name: e.target.value })}
            />
          </label>
          <label>
            地点编号
            <input
              value={location.location_key}
              onChange={(e) => setLocation({ ...location, location_key: e.target.value })}
            />
          </label>
        </div>
        <div className="phone-row">
          <button
            className="outline"
            disabled={disabled || missing}
            onClick={() => void queue('添加地点', 'add_city', { city: location })}
          >
            添加地点
          </button>
          <button
            className="danger"
            disabled={disabled || missing}
            onClick={() => void queue('移除地点', 'remove_city', { city: location })}
          >
            移除地点
          </button>
        </div>
        <small>先添加地点，再用同一编号发送天气。点击上报的地点可填入表单。</small>
        {cities && typeof cities.reply === 'object' && 'Cities' in cities.reply && (
          <>
            <EventRow event={cities} />
            <div className="phone-row">
              {cities.reply.Cities.map((city) => (
                <button key={city.location_key} className="outline" onClick={() => setLocation(city)}>
                  {city.name} · {city.location_key}
                </button>
              ))}
            </div>
          </>
        )}
        <hr />
        <div className="phone-row">
          <strong>温标与预警</strong>
          <button
            className="outline"
            disabled={disabled}
            onClick={() => void queue('查询天气设置', 'weather_config')}
          >
            查询设置
          </button>
        </div>
        <div className="phone-row">
          <Picker
            value={unit}
            label="温标"
            onChange={setUnit}
            options={[
              { value: 'Celsius', label: '摄氏度' },
              { value: 'Fahrenheit', label: '华氏度' },
            ]}
          />
          <label>
            <input type="checkbox" checked={alerts} onChange={(e) => setAlerts(e.target.checked)} />
            天气预警
          </label>
          <button
            className="outline"
            disabled={disabled}
            onClick={() => void queue('设置温标与预警', 'set_weather_config', { unit, alerts })}
          >
            发送设置
          </button>
        </div>
        {config && <EventRow event={config} />}
      </div>
      <Report {...props} location={location} />
    </div>
  )
}
