import {
  mount,
  tools,
  main,
  el,
  row,
  small,
  field,
  select,
  button,
  number,
  run,
  note,
  call,
} from './panel.js'

mount(() => {
  let rows = [],
    seq = 0,
    wanted
  const list = select({}, '模拟输入', render)
  list.className = 'grow'
  tools.append(
    list,
    button('刷新', () => read()),
  )
  main.className = 'stack'

  function render() {
    const r = rows.find((x) => x.type === list.value)
    if (!r) return main.replaceChildren(small('当前设备没有可调输入'))
    const form = el('form')
    const values = []
    const check = el('input', { type: 'checkbox', checked: r.value === true })
    if (r.kind === 'boolean') form.append(row(check, '连接外接电源'))
    for (const f of r.fields) {
      const items = []
      for (let i = 0; i < f.count; i++) {
        const input = number(
          f.values[i] ??
            (r.type === 'gnss' && !['latitude_udeg', 'longitude_udeg'].includes(f.name) ? 0 : ''),
          f.min / f.scale,
          f.max / f.scale,
          1 / f.scale,
        )
        const label =
          (f.count > 1 ? f.label.split(' ')[0] + ' ' + (f.count === 3 ? 'XYZ'[i] : i) : f.label) +
          ' ' +
          f.unit
        input.title = label + ' · ' + input.min + ' 至 ' + input.max
        form.append(field(label, input))
        if (r.type === 'battery_level') {
          const slider = el('input', {
            type: 'range',
            min: input.min,
            max: input.max,
            step: input.step,
            value: input.value,
            ariaLabel: label,
          })
          slider.oninput = () => {
            input.value = slider.value
          }
          input.oninput = () => {
            slider.value = input.value
          }
          form.append(slider)
        }
        items.push(input)
      }
      values.push(() => {
        const raw = items.map((input) => Math.round(input.valueAsNumber * f.scale))
        return [f.name, f.count === 1 ? raw[0] : raw]
      })
    }
    const apply = el('button', { className: 'primary', type: 'submit' }, '应用')
    form.onsubmit = (e) => {
      e.preventDefault()
      const obj = Object.fromEntries(values.map((read) => read()))
      const value = r.kind === 'boolean' ? check.checked : r.kind === 'integer' ? obj[r.type] : obj
      void run(() => read('write', r.type, value), apply)
    }
    form.append(apply)
    if (r.reset)
      form.append(button(r.type === 'gnss' ? '关闭信号' : '恢复初始输入', () => read('reset', r.type)))
    main.replaceChildren(small('当前读数 · ' + r.summary), form)
    if (r.type === 'battery_level') main.append(small('此处写入模拟电量，表盘显示由固件采样和电量算法决定。'))
  }
  async function read(op = 'read', type, value) {
    const revision = ++seq
    const result = await call(op, { type, value })
    if (revision !== seq) return
    rows = result
    const current = wanted || list.value
    wanted = undefined
    list.replaceChildren(...rows.map((r) => el('option', { value: r.type }, r.label)))
    if (rows.some((r) => r.type === current)) list.value = current
    render()
    if (op !== 'read') note('已写入并刷新读数')
  }
  return {
    update(s, first) {
      if (first || s.intent) {
        wanted = s.intent?.type
        void run(() => read())
      }
    },
  }
})
