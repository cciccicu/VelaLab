import { invoke } from '@tauri-apps/api/core'

export type Device = {
  official?: boolean
  instance: string
  display_name: string
  model: string
  model_name: string
  version: string
  screen: [number, number]
  pid: number | null
}
export type Model = {
  variant?: { primary: string; label: string; advanced: boolean }
  official?: boolean
  id: string
  name: string
  screen: [number, number]
  radius: number
  versions: string[]
  canopusVersions: string[]
  localFirmwareOnly?: boolean
  quickAppNotes?: Record<string, string>
  buttons: ('home' | 'sport' | 'down')[]
  crown: boolean
  xring: boolean
  experimental: boolean
}
export type Catalogue = {
  items: Device[]
  models: Model[]
  issues: string[]
  initial: string | null
  officialSupported: boolean
}
export function modelLabel(name: string, board: string) {
  const suffix = ' (' + board.toUpperCase() + ')'
  return name.endsWith(suffix) ? name.slice(0, -suffix.length) : name
}
export type Skin = { body: string; width: number; height: number; x: number; y: number }
export type Status = {
  inspecting?: boolean
  canStopApp?: boolean
  pid: number | null
  running: boolean
  session: string | null
  started: string | null
  boot: { state: 'starting' | 'ready' | 'failed'; error?: { message: string } } | null
  fault: string | null
  paused: boolean
  panel: 'awake' | 'off' | 'always_on' | null
  bluetooth: 'connected' | 'disconnected' | 'connecting' | 'astrobox' | 'lost' | null
  debug: boolean
  tools: boolean
  displayed: boolean
  generation: number
}
export type Preferences = {
  theme: 'light' | 'dark' | 'auto'
  raw: boolean
  screenshotDir?: string
  shortcuts: boolean
}
export type Box = [number, number, number, number]
export type Point = { x: number; y: number }
export const pickFile = (save = false, name?: string) => invoke<string | null>('pick_file', { save, name })
export const sendInput = (token: string, event: object) => invoke<void>('input', { token, event })
export function readPrefs(): Preferences {
  const saved = localStorage.getItem('preferences')
  return { theme: 'light', raw: false, shortcuts: true, ...JSON.parse(saved ?? '{}') }
}

export function bytes(n: number | null) {
  if (n == null) return '—'
  if (n < 1024) return n + ' B'
  const i = Math.min(3, Math.floor(Math.log(n) / Math.log(1024)))
  return (n / 1024 ** i).toFixed(1) + ' ' + ['B', 'KiB', 'MiB', 'GiB'][i]
}
