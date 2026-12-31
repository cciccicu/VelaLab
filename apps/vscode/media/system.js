import {
  mount,
  tools,
  main,
  el,
  row,
  small,
  field,
  select,
  number,
  button,
  input,
  call,
  run,
  note,
} from './panel.js'
const sections = {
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

const modes = {
  AlwaysOn: ['关闭', '定时', '自动'],
  WristTilt: ['关闭', '定时', '全天'],
}

const clock = (n) => [Math.floor(n / 60), n % 60].map((x) => String(x).padStart(2, '0')).join(':')
const minutes = (time) => time.split(':').reduce((a, n) => a * 60 + Number(n), 0)
function label(key, v) {
  if (v == null) return '未设置'
  if (typeof v === 'object') return clock(v.start_minute) + ' – ' + clock(v.end_minute)
  if (typeof v === 'boolean')
    return ['CrownSide', 'WristSide'].includes(key) ? '方向 ' + Number(v) : v ? '开启' : '关闭'
  if (v === 'automatic') return '自动'
  if (['ScreenTimeout', 'ReturnHome'].includes(key))
    return v % 60000 === 0 ? v / 60000 + ' 分钟' : v / 1000 + ' 秒'
  return modes[key]?.[v] ?? String(v)
}
function editor({ key, values }, live) {
  if (values === 'LocalTimeWindow') {
    const start = input('开始', clock(live?.start_minute ?? 0), 'time')
    const end = input('结束', clock(live?.end_minute ?? 0), 'time')
    start.required = end.required = true
    return [
      row(field('开始', start), field('结束', end)),
      () => ({ start_minute: minutes(start.value), end_minute: minutes(end.value) }),
    ]
  }
  if (values.Brightness) {
    const { min, max } = values.Brightness
    const n = number(live ?? min, min, max)
    const slider = el('input', { type: 'range', min, max, value: n.value, ariaLabel: '亮度' })
    slider.oninput = () => (n.value = slider.value)
    n.oninput = () => (slider.value = n.value)
    return [row(slider, n), () => n.valueAsNumber]
  }
  const list =
    values === 'Switch'
      ? [false, true]
      : values.Mode
        ? Array.from({ length: values.Mode.max + 1 }, (_, i) => i)
        : [...(values.Milliseconds.automatic ? ['automatic'] : []), ...values.Milliseconds.choices]
  const box = select(Object.fromEntries(list.map((v, i) => [i, label(key, v)])), '设置值')
  if (live != null) box.value = String(list.indexOf(live))
  box.required = true
  return [box, () => list[Number(box.value)]]
}
mount(
  () => {
    let catalog,
      rev = 0
    const group = select({}, '设置分组', () => list())
    const item = select({}, '设置项', load)
    tools.append(group, item, button('刷新', load))
    const entries = () => catalog.entries.filter((e) => Object.hasOwn(sections[group.value], e.key))
    function list() {
      item.replaceChildren(
        ...entries().map((e) => el('option', { value: e.key }, sections[group.value][e.key])),
      )
      return load()
    }
    async function load() {
      const id = ++rev
      const key = item.value
      if (!key) return
      main.replaceChildren(small('正在读取…'))
      const result = await call('read', { key })
      if (id === rev) render(key, result)
    }
    function render(key, result) {
      const entry = entries().find((e) => e.key === key)
      const live = result.live.Ok
      const info = el('div', { className: 'stack' })
      main.replaceChildren(info)
      info.append(
        el(
          'strong',
          {},
          sections[group.value][key] + ' · ' + (result.live.Err ? '读取失败' : label(key, live)),
        ),
      )
      if (result.live.Err) info.append(small(result.live.Err))
      if (result.published.Err) info.append(small('已发布值读取失败 · ' + result.published.Err))
      else if (result.published.Ok != null)
        info.append(small('设备已发布 · ' + label(key, result.published.Ok)))
      if (!entry.writable) {
        info.append(small('此项只读'))
        return
      }
      const [control, value] = editor(entry, live)
      const save = el('button', { className: 'primary', type: 'submit' }, '应用')
      const form = el('form', {}, control, save)
      form.onsubmit = (e) => {
        e.preventDefault()
        const id = ++rev
        void run(async () => {
          let saved
          try {
            saved = await call('write', { key, value: value() })
          } catch (error) {
            if (id !== rev) return
            if (error.details?.last) render(key, error.details.last)
            throw error
          }
          if (id !== rev) return
          render(key, saved)
          note(
            saved.commit === 'Confirmed'
              ? '设备已确认保存'
              : saved.commit === 'Submitted'
                ? '已提交，设备未确认保存'
                : catalog.can_commit
                  ? '已写入，未收到保存确认'
                  : '已写入，由固件自行保存',
          )
        }, save)
      }
      info.append(form)
      if (key === 'QuietHours') info.append(small('应用时段会开启勿扰并关闭全天勿扰'))
    }
    void run(async () => {
      catalog = await call('catalog')
      for (const [name, keys] of Object.entries(sections))
        if (catalog.entries.some((e) => e.key in keys)) group.append(el('option', { value: name }, name))
      if (group.options.length) await list()
      else main.append(small('当前固件没有可用的设置项'))
    })
  },
  (s) =>
    !s.running ? '设备已关机' : !s.ready ? '设备正在启动' : !s.tools ? '请在设备配置中启用调试工具'
      : !s.debug ? '本次运行未开放调试端口，请以调试模式重新启动设备' : '',
)
