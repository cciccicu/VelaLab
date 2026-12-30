import * as vscode from 'vscode'
import { message } from '../client'
import { choose } from '../ui'

type Range = { min: number; max: number; unit: string; count: number }
type Field = Range & { name: string }
type Input =
  | { kind: 'boolean' }
  | ({ kind: 'integer' } & Range)
  | { kind: 'object'; fields: Field[]; nullable: boolean }
type Scalar = number | number[] | boolean
export type Value = Scalar | Record<string, Scalar>
export type Reading = { type: string; input: Input; value: Value; samples: number | null }
export type Signal = { rate: number; samples: number[] }

export const names: Record<string, string> = {
  battery_level: '模拟电量',
  battery: '电压和负载',
  power: '外接电源',
  temperature: '芯片温度输入',
  acceleration: '加速度',
  gyroscope: '角速度',
  magnetic: '磁场',
  motion: '九轴同步输入',
  barometer: '气压和温度',
  light: '环境光',
  gnss: '卫星定位',
  mv: '电压',
  load_ma: '负载',
  pa: '气压',
  centi_c: '温度',
  latitude_udeg: '纬度',
  longitude_udeg: '经度',
  altitude_dm: '海拔',
  speed_cms: '速度',
  course_deci_deg: '航向',
  mg: '加速度',
  mdps: '角速度',
  nt: '磁场',
}

// The server describes integer ranges in hardware units. Input and readback use the same scale.
const units: Record<string, [string, number]> = {
  '0.01 °C': ['°C', 100],
  'µ°': ['°', 1_000_000],
  dm: ['m', 10],
  'cm/s': ['m/s', 100],
  '0.1°': ['°', 10],
  mdps: ['°/s', 1000],
  raw: ['原始值', 1],
}

function fields({ type, value, input }: Reading) {
  const specs: Field[] =
    input.kind === 'object' ? input.fields : input.kind === 'integer' ? [{ ...input, name: type }] : []
  return specs.map((spec) => {
    const [unit, scale] = units[spec.unit] ?? [spec.unit, 1]
    const axes = spec.count === 3 ? ' X Y Z' : spec.count === 2 ? ' 通道 0、1' : ''
    const label = names[spec.name] + axes
    const raw = input.kind === 'object' ? (value as Record<string, Scalar>)[spec.name] : value
    const values = (Array.isArray(raw) ? raw : typeof raw === 'number' ? [raw] : []).map((n) => n / scale)
    return { ...spec, label, unit, scale, values }
  })
}

export function summary(row: Reading) {
  if (row.type === 'power') return row.value ? '已接入' : '已断开'
  if (row.type === 'gnss') return (row.value as { signal: boolean }).signal ? '有信号' : '无信号'
  return fields(row)
    .map((f) => f.values.join(', ') + ' ' + f.unit)
    .join(' · ')
}

function numbers(text: string) {
  return text
    .trim()
    .split(/[\s,，]+/)
    .map((value) => (value ? Number(value) : NaN))
}

export async function editReading(row: Reading): Promise<Value> {
  if (row.input.kind === 'boolean') {
    const choice = await choose(
      vscode.window.showQuickPick(
        [
          { label: '接入电源', value: true },
          { label: '断开电源', value: false },
        ],
        { title: '外接电源' },
      ),
    )
    return choice.value
  }

  const specs = fields(row)
  const count = specs.reduce((n, spec) => n + spec.count, 0)
  const location = row.type === 'gnss'
  const parse = (text: string) => {
    const values = numbers(text)
    if (location && values.length === 2) values.push(0, 0, 0)
    if (values.length !== count)
      throw new Error(`按顺序输入 ${location ? '2 或 5' : count} 个数，用空格或逗号分隔`)
    const result: Record<string, number | number[]> = {}
    let index = 0
    for (const f of specs) {
      const raw = values.slice(index, index + f.count).map((value) => {
        const scaled = value * f.scale
        const rounded = Math.round(scaled)
        if (
          !Number.isFinite(scaled) ||
          rounded < f.min ||
          rounded > f.max ||
          Math.abs(rounded - scaled) > 1e-6
        )
          throw new Error(
            `${f.label} 范围为 ${f.min / f.scale} 至 ${f.max / f.scale} ${f.unit}，步长 ${1 / f.scale}`,
          )
        return rounded
      })
      index += f.count
      result[f.name] = f.count === 1 ? raw[0] : raw
    }
    return row.input.kind === 'object' ? result : result[row.type]
  }

  const input = await choose(
    vscode.window.showInputBox({
      title: names[row.type],
      value: specs.flatMap((f) => f.values).join(', '),
      placeHolder: location ? '例如 31.2304, 121.4737' : undefined,
      prompt: location
        ? '纬度、经度（度），可追加海拔（米）、速度（米/秒）、航向（度），后三项默认 0'
        : specs.map((f) => `${f.label}（${f.unit}）`).join('，') + (count > 1 ? '，用空格或逗号分隔' : ''),
      validateInput(text) {
        try {
          parse(text)
        } catch (e) {
          return message(e)
        }
      },
    }),
  )
  return parse(input)
}

export async function editSignal(): Promise<Signal> {
  const text = await choose(
    vscode.window.showInputBox({
      title: '循环输入光学采样',
      prompt: '先输入频率（Hz），再输入一组 24 位光学计数，用空格或逗号分隔',
      placeHolder: '例如 25, 12000, 13000, 12500',
      validateInput(text) {
        const [rate, ...values] = numbers(text)
        if (!Number.isInteger(rate) || rate < 1) return '请输入正整数频率'
        if (!values.length || values.some((n) => !Number.isInteger(n) || n < 0 || n > 0xffffff))
          return '至少需要一个 0 至 16777215 之间的整数样本'
      },
    }),
  )
  const [rate, ...samples] = numbers(text)
  return { rate, samples }
}
