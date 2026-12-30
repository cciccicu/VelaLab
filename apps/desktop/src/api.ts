import { invoke } from '@tauri-apps/api/core'

export type Device = {
  instance: string
  display_name: string
  model: string
  model_name: string
  version: string
  screen: [number, number]
  pid: number | null
}
export type Model = {
  id: string
  name: string
  screen: [number, number]
  radius: number
  versions: string[]
  buttons: ('home' | 'sport' | 'down')[]
  crown: boolean
  xring: boolean
  experimental: boolean
}
export type Catalogue = { items: Device[]; models: Model[]; issues: string[] }
export function modelLabel(name: string, board: string) {
  const suffix = ' (' + board.toUpperCase() + ')'
  return name.endsWith(suffix) ? name.slice(0, -suffix.length) : name
}
export type Skin = { body: string; width: number; height: number; x: number; y: number }
export type Status = {
  running: boolean
  session: string | null
  started: string | null
  boot: { state: 'starting' | 'ready' | 'failed'; error?: { message: string } } | null
  fault: string | null
  panel: 'awake' | 'off' | 'always_on' | null
  bluetooth: 'connected' | 'disconnected' | 'connecting' | 'astrobox' | 'lost' | null
  debug: boolean
  generation: number
}
export type Preferences = {
  theme: 'light' | 'dark' | 'auto'
  skin: boolean
  raw: boolean
  screenshotDir?: string
  shortcuts: boolean
}
export type Box = [number, number, number, number]
export type Point = { x: number; y: number }
export const pickFile = (save = false) => invoke<string | null>('pick_file', { save })
export const sendInput = (token: string, event: object) => invoke<void>('input', { token, event })
export function readPrefs(): Preferences {
  const saved = localStorage.getItem('preferences')
  return { theme: 'light', skin: true, raw: false, shortcuts: true, ...JSON.parse(saved ?? '{}') }
}
