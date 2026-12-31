import * as vscode from 'vscode'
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

export function fields({ type, value, input }: Reading) {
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
