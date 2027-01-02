import type { FileMethods } from './files'
import type { DebugMethods } from './panels'
import type { TerminalMethods } from './terminals'
import type { HardwareMethods } from './hardware'
import type { InspectorMethods } from './inspector'
import type { ResourceMethods } from './resources'

export type Kind = 'quickapp' | 'watchface' | 'canopus'
export const kinds = { quickapp: '快应用', watchface: '表盘', canopus: 'Canopus 模块' }
export type Project = { entry: string; root: string; kind: Kind; target: string | null }
export type Target = { id: string; name: string; detail: string }
export type Template = 'c' | 'rust' | 'c-ui' | 'rust-ui'
export type BuildSettings = { target?: string; compiler?: 'easyface'; id?: string }
export type Artifact = { kind: Kind; path: string; target: string | null }
export type ToolSelection = { entry?: string; kind?: Kind | 'easyface'; language?: 'c' | 'rust' }
export type Report = {
  ready: boolean
  kind: string
  source: 'builtin' | 'managed' | 'external' | 'custom'
  missing: string[]
  version: string | null
  path: string | null
}
export type Device = {
  id: string
  name: string
  model: string
  board: string
  version: string
  running: boolean
}
export type Preset = {
  board: string
  name: string
  variant: { primary: string; label: string; advanced: boolean }
  versions: string[]
  canopusVersions: string[]
  experimental: boolean
  localFirmwareOnly: boolean
  quickAppNotes: Record<string, string>
}
type Instance = { id: string }
export type CreateDevice = Instance & { name: string; board: string; version: string; ota?: string; runtime?: string; screen?: Record<string, string | number> }
export type CreateProgress = { message: string; live: boolean }
export type Session = Instance & { session: string }
export type State = {
  official?: boolean
  inspecting?: boolean
  canStopApp?: boolean
  paused: boolean
  running: boolean
  ready: boolean
  hasLogs: boolean
  session: string | null
  fault: string | null
  bluetooth: string | null
  tools: boolean
  debug: boolean
  screen: 'off' | 'awake' | 'always_on' | null
  generation: number | null
}
export type Receipt = {
  resource: string
  status: 'confirmed' | 'accepted' | 'skipped'
  current: boolean | null
  rebootRequired: boolean | null
}
type Launch = { status: 'confirmed' | 'accepted' | 'sent'; rebootRequired: boolean | null; pid?: number }
export type Source = 'quickapp' | 'navigation' | 'system'
type LogBatch = {
  gap: boolean
  truncated: boolean
  cursor: unknown
  entries: Array<{ time: string; task: number; level: string | null; tag: string | null; message: string }>
}

export type Button = 'down' | 'home' | 'sport'
export type Display = { size: [number, number]; radius: number; buttons: Button[]; crown: boolean }
export type Skin = { width: number; height: number; x: number; y: number; body: string }
type Service = 'enabled' | 'disabled' | 'removed'
type Config = { display_name: string; debug_service: Service; development_setup: { language: string } | null }

export type Methods = FileMethods &
  DebugMethods &
  TerminalMethods &
  HardwareMethods &
  InspectorMethods &
  ResourceMethods & {
    'device/officialPresets': [{}, import('./official').OfficialPresets]
    'host/version': [{}, { version: string }]
    'device/officialAction': [Session & { action: string; arg?: string }, unknown]
    'device/observe': [Instance & { token: string }, void]
    'device/preview': [Session & { token: string }, void]
    'device/display': [Instance, Display]
    'device/skin': [Instance, Skin | null]
    'device/button': [Session & { button: Button; duration: number }, void]
    'device/wake': [Session, void]
    'device/pause': [Session, boolean]
    'device/resume': [Session, boolean]
    'device/clone': [Instance & { name: string; destination: string }, void]
    'device/reset': [Instance & { ota?: string }, string | null]
    'device/cache': [{}, { cached_bytes: number; files: Record<string, {
      managed: boolean; cached_bytes: number; versions: { board: string; version: string }[]; state: string
    }> }]
    'device/removeFirmware': [{ board: string; version: string }, { result: string; marker_error?: string }]
    'device/canopusDevelopment': [Instance & { request: { action: string; path?: string; target?: string; prepare_tools?: boolean } },
      { target_id?: string; active?: boolean; prepared?: boolean }]
    'device/delete': [Instance, void]
    'device/config': [Instance, Config]
    'device/configure': [Instance & { name?: string; service?: Service; language?: string }, Config]
    'project/entries': [{ root: string }, Project[]]
    'project/init': [{ root: string; kind: Kind; target?: string; template?: Template; id?: string }, Project]
    'project/targets': [{ entry: string } | { kind: Kind }, Target[]]
    'project/check': [ToolSelection, Report]
    'project/installTools': [ToolSelection & { from?: string }, Report]
    'project/build': [BuildSettings & { entry: string; release: boolean }, Artifact[]]
    'device/list': [{}, Array<Device | { id: string; error: string }>]
    'device/status': [Instance, State]
    'device/start': [Instance, State]
    'device/stop': [Instance, { stopped: boolean; reason: string }]
    'device/presets': [{}, Preset[]]
    'device/create': [CreateDevice & { token: string }, Instance]
    'device/install': [Session & { kind: Kind; path: string }, Receipt]
    'device/launch': [Session & { kind: Kind; resource: string; restart: boolean }, Launch]
    'device/logs': [Session & { source: Source; cursor?: unknown }, LogBatch]
    'device/screenshot': [Session & { path: string }, { path: string }]
  }
