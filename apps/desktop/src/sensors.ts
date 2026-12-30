import { invoke } from '@tauri-apps/api/core'

interface Range {
  min: number
  max: number
  count: number
  unit: string
}
export interface Field extends Range {
  name: string
}
type InputSpec =
  | { kind: 'boolean' }
  | ({ kind: 'integer' } & Range)
  | { kind: 'object'; nullable: boolean; fields: Field[] }
export type Scalar = number | number[] | boolean
export interface Reading {
  type: string
  input: InputSpec
  value: Scalar | Record<string, Scalar>
  samples: number | null
}


export const readHardware = (token: string) => invoke<Reading[]>('hardware_read', { token })

export function batteryLabel(rows: Reading[]) {
  const cell = rows.find((r) => r.type === 'battery_level' || r.type === 'battery')
  if (!cell) return ''
  const level = cell.type === 'battery_level' ? cell.value + '%' : (cell.value as { mv: number }).mv + ' mV'
  return level + (rows.some((r) => r.type === 'power' && r.value) ? ' · 已接电' : '')
}
