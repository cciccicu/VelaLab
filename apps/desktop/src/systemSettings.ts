// Mirror the device catalog. Firmware-specific limits and write permissions stay in Rust.
export type Values =
  | 'Switch'
  | 'LocalTimeWindow'
  | { Mode: { max: number } }
  | { Brightness: { min: number; max: number } }
  | { Milliseconds: { choices: number[]; automatic: boolean } }
export type Entry = { key: string; values: Values; writable: boolean }
export type Catalog = { entries: Entry[]; can_commit: boolean }
export type TimeWindow = { start_minute: number; end_minute: number }
export type Value = boolean | number | 'automatic' | TimeWindow
export type Observation<T> = { Ok: T; Err?: never } | { Err: string; Ok?: never }
export type Reading = { live: Observation<Value | null>; published: Observation<Value | null> }
export type Saved = { reading: Reading; commit: 'Confirmed' | 'Submitted' | null }

export const sections: Record<string, Record<string, string>> = {
  显示与亮度: {
    ScreenTimeout: '自动息屏',
    ReturnHome: '自动返回表盘',
    AutoBrightness: '自动亮度',
    Brightness: '屏幕亮度',
    Sunlight: '阳光模式',
    AlwaysOn: '息屏表盘',
    AlwaysOnHours: '息屏表盘时段',
  },
  唤醒与手势: {
    WristTilt: '抬腕亮屏',
    WristHours: '抬腕亮屏时段',
    SingleTap: '单击亮屏',
    DoubleTap: '双击亮屏',
    Palm: '覆掌息屏',
    SlideUp: '上滑亮屏',
    QuickGesture: '快捷手势',
  },
  通知: {
    NotifyCenter: '通知中心',
    RedDot: '未读红点',
    NotifyScreen: '收到通知时亮屏',
    NotifyLockedPhone: '仅手机锁屏时通知',
    NotifyOnlyWorn: '仅佩戴时通知',
    NotifyRaiseWrist: '抬腕通知',
    NotifyWristDrop: '落腕通知',
    NotifyHangWrist: '垂腕通知',
  },
  勿扰: {
    ManualDnd: '手动勿扰',
    QuietEnabled: '勿扰模式',
    QuietAllDay: '全天勿扰',
    QuietHours: '勿扰时段',
    SyncDnd: '同步手机勿扰状态',
  },
  振动与佩戴: {
    VibrationDisabled: '停用振动',
    VibrationMode: '振动模式',
    VibrateLauncher: '桌面振动',
    VibrateBack: '返回振动',
    OffBody: '离腕模式',
    WristSide: '佩戴手腕',
    CrownSide: '表冠方向',
  },
  功能与定位: {
    WatchfaceEdit: '允许编辑表盘',
    ControlLabels: '控制中心显示文字',
    Screenshot: '设备截屏',
    GnssMode: '卫星定位模式',
  },
}

const modes: Record<string, string[]> = {
  AlwaysOn: ['关闭', '定时', '自动'],
  WristTilt: ['关闭', '定时', '全天'],
}

// These preferences are represented by booleans, but select a side rather than enabling a feature.
export function isSide(entry: Entry) {
  return entry.key === 'CrownSide' || entry.key === 'WristSide'
}

export function minutesText(minutes: number) {
  return [Math.floor(minutes / 60), minutes % 60].map((v) => String(v).padStart(2, '0')).join(':')
}

export function labelFor(entry: Entry, value: Value) {
  if (value === 'automatic') return '自动'
  if (typeof value === 'boolean') return isSide(entry) ? '方向 ' + Number(value) : value ? '开启' : '关闭'
  if (typeof value === 'object') {
    const { start_minute: start, end_minute: end } = value
    return minutesText(start) + (end < start ? ' 至次日 ' : ' 至 ') + minutesText(end)
  }
  if (typeof entry.values === 'object') {
    if ('Milliseconds' in entry.values)
      return value % 60000 === 0 ? value / 60000 + ' 分钟' : value / 1000 + ' 秒'
    if ('Mode' in entry.values) return modes[entry.key]?.[value] ?? '模式 ' + value
  }
  return String(value)
}

export function choices(entry: Entry) {
  const { values } = entry
  const items: Value[] = []
  if (isSide(entry)) items.push(false, true)
  else if (typeof values === 'object') {
    if ('Mode' in values) {
      for (let n = 0; n <= values.Mode.max; n++) items.push(n)
    } else if ('Milliseconds' in values) {
      if (values.Milliseconds.automatic) items.push('automatic')
      items.push(...values.Milliseconds.choices)
    }
  }
  return items.map((v) => ({ value: String(v), label: labelFor(entry, v) }))
}

export function rangeText(entry: Entry) {
  const { values } = entry
  if (values === 'Switch' && !isSide(entry)) return '开 / 关'
  if (values === 'LocalTimeWindow') return '本地时间，可跨午夜'
  if (typeof values === 'object' && 'Brightness' in values)
    return values.Brightness.min + ' – ' + values.Brightness.max
  return choices(entry)
    .map((v) => v.label)
    .join('、')
}
