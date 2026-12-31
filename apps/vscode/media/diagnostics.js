import {
  mount,
  context,
  tools,
  main,
  el,
  small,
  select,
  button,
  input,
  call,
  copy,
  poll,
  note,
} from './panel.js'

const sections = {
  overview: '设备概览',
  faults: '故障记录',
  tasks: '任务列表',
  system: '系统与内存',
  storage: '存储用量',
  hardware: '硬件读数',
  guest: '调试服务',
}
const units = (n) =>
  n == null
    ? '—'
    : n < 1024
      ? n + ' B'
      : n < 1048576
        ? (n / 1024).toFixed(1) + ' KiB'
        : (n / 1048576).toFixed(2) + ' MiB'
const format = (v) =>
  v == null
    ? '—'
    : typeof v === 'boolean'
      ? v
        ? '是'
        : '否'
      : typeof v === 'object'
        ? JSON.stringify(v)
        : String(v)
function fields(record) {
  const list = el('dl')
  for (const [name, value] of Object.entries(record))
    list.append(el('dt', {}, name), el('dd', {}, format(value)))
  return list
}
function faults(f) {
  const section = el('section')
  if (f.last_reset)
    section.append(
      fields({ 最近复位: f.last_reset.reason, 时间: f.last_reset.at, 代次: f.last_reset.generation }),
    )
  for (const item of f.uart) section.append(fields({ 串口故障: item.reason, 寄存器: item.registers }))
  if (f.live_error) section.append(small(f.live_error.message))
  if (f.live) section.append(fields({ 当前寄存器: f.live.registers }))
  if (!section.childElementCount) section.append(small('未检测到已知故障'))
  return section
}
mount(
  () => {
    let data,
      raw = false,
      paused = false
    const kind = select(sections, '诊断项目', () => {
      data = undefined
      read()
    })
    const path = input('设备目录', '/data')
    const filter = input('搜索任务名或 PID', '', 'search')
    filter.oninput = render
    path.onkeydown = (e) => {
      if (e.key === 'Enter') read()
    }
    const toggle = button('原始结果', () => {
      raw = !raw
      toggle.textContent = raw ? '摘要' : '原始结果'
      render()
    })
    const pause = button('暂停', () => {
      paused = !paused
      pause.textContent = paused ? '继续' : '暂停'
      if (paused) reader.stop()
      else read()
    })
    tools.append(
      kind,
      path,
      filter,
      button('刷新', read),
      pause,
      toggle,
      button('复制', () => data && copy(JSON.stringify(data, null, 2))),
    )
    function render() {
      if (!data) return
      const top = main.scrollTop
      main.replaceChildren()
      if (raw) main.append(el('pre', {}, JSON.stringify(data, null, 2)))
      else
        switch (kind.value) {
          case 'overview': {
            const { status: s, resources: r, diagnostics: d } = data
            main.append(
              fields({
                设备: s.display_name,
                型号: s.model_name,
                固件: s.version,
                分辨率: s.screen?.join(' × '),
                状态: !s.pid
                  ? '已关机'
                  : s.boot?.state === 'ready'
                    ? '运行中'
                    : s.boot?.state === 'failed'
                      ? '启动异常'
                      : '启动中',
                进程: s.pid,
                运行内存: units(r?.rss_bytes),
                累计CPU: r?.cpu_ms != null ? r.cpu_ms + ' ms' : null,
                设备负载: d?.cpu_load,
                启动时间: s.started,
                复位代次: s.boot_generation,
                'GDB 端口': s.debug?.gdb,
                'UART 端口': s.debug?.uart,
              }),
            )
            for (const issue of [
              s.boot?.error,
              s.worker_error,
              s.clock_error,
              s.qmp_error,
              ...Object.values(data.issues || {}),
            ])
              if (issue) main.append(el('p', { className: 'error' }, issue.message))
            if (data.faults) main.append(faults(data.faults))
            break
          }
          case 'tasks': {
            const q = filter.value.trim().toLowerCase()
            for (const item of data.entries.filter((t) => (t.name + ' ' + t.pid).toLowerCase().includes(q))) {
              main.append(
                el(
                  'section',
                  {},
                  el('strong', {}, item.name + ' · ' + item.pid),
                  '　' + item.state,
                  small(
                    '　优先级 ' +
                      item.priority +
                      ' · CPU ' +
                      format(item.cpu_load) +
                      ' · 栈 ' +
                      units(item.stack_used_bytes) +
                      ' / ' +
                      units(item.stack_bytes),
                  ),
                ),
              )
            }
            if (!main.childElementCount) main.append(small('未找到匹配任务'))
            if (data.missing.length) main.append(small('未读到的任务 · ' + data.missing.join(', ')))
            break
          }
          case 'faults':
            main.append(faults(data))
            break
          case 'storage':
            main.append(
              fields({
                目录: data.path,
                总量: units(data.total_bytes),
                已用: units(data.total_bytes - data.free_bytes),
                可用: units(data.available_bytes),
                空闲: units(data.free_bytes),
                块大小: units(data.block_bytes),
              }),
            )
            break
          case 'system':
            main.append(
              fields({
                内核: data.kernel,
                设备负载: data.cpu_load,
                服务负载: data.service.cpu_load,
                语言: data.locale,
                时区: data.time_zone,
                新手引导: data.tutorial,
              }),
            )
            for (const h of data.heaps)
              main.append(
                el(
                  'section',
                  {},
                  h.name,
                  fields({
                    总量: units(h.total_bytes),
                    已用: units(h.used_bytes),
                    空闲: units(h.free_bytes),
                    最大可用块: units(h.largest_free_bytes),
                  }),
                ),
              )
            break
          case 'guest':
            main.append(
              fields({
                版本: data.version,
                请求数: data.requests,
                服务运行时间: data.uptime_ms + ' ms',
                设备时间: new Date(data.realtime_ms).toLocaleString(),
              }),
            )
            break
          case 'hardware': {
            const { readings, ...other } = data
            main.append(fields({ ...other, ...readings }))
          }
        }
      main.scrollTop = top
    }
    function read() {
      path.hidden = kind.value !== 'storage'
      filter.hidden = kind.value !== 'tasks'
      pause.hidden = ['faults', 'storage'].includes(kind.value) || !context.running
      if (!data) main.replaceChildren(small('正在读取…'))
      reader.start()
    }
    const reader = poll(async (valid) => {
      const result = await call(kind.value, { path: path.value || '/data' })
      if (!valid()) return false
      data = result
      render()
      note(context.name + ' · ' + new Date().toLocaleTimeString() + ' 更新')
      return !paused && !pause.hidden
    }, 3000)
    return {
      update(s) {
        for (const o of kind.options) {
          o.disabled =
            o.value === 'overview'
              ? false
              : o.value === 'faults'
                ? !s.hasLogs
                : !s.running || (o.value !== 'hardware' && (!s.tools || !s.ready))
        }
        if (kind.selectedOptions[0]?.disabled) kind.value = 'overview'
        if (!paused || !data) read()
      },
      visible(v) {
        if (!v) reader.stop()
        else if (!paused) read()
      },
      dispose: reader.stop,
    }
  },
  () => '',
)
