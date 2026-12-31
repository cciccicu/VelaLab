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
const names = { wake: '唤醒', delay: '等待', tap: '点击', swipe: '滑动', button: '按键', crown: '旋转表冠' }
const fields = {
  x: '起点 X',
  y: '起点 Y',
  to_x: '终点 X',
  to_y: '终点 Y',
  duration_ms: '时长 (ms)',
  steps: '旋转步数',
}
const buttons = { home: '主键', sport: '运动键', down: '下键' }

mount(() => {
  let steps = [],
    display,
    editing = false,
    busy = false
  const type = select(names, '操作类型')
  const add = button('添加', () => {
    steps.push(sample(type.value))
    render()
    main.scrollTop = main.scrollHeight
  })
  const editor = el('textarea', { className: 'editor', ariaLabel: '动作数组', spellcheck: false })
  const json = button('JSON', () => {
    if (editing) {
      const data = JSON.parse(editor.value)
      if (
        !Array.isArray(data) ||
        data.some((s) => typeof s?.type !== 'string' || !Object.hasOwn(names, s.type))
      )
        throw new Error('请输入有效的动作数组')
      steps = data
    } else editor.value = JSON.stringify(steps, null, 2)
    editing = !editing
    render()
  })
  const cancel = button('取消编辑', () => {
    editing = false
    render()
  })
  const stop = button(
    '停止',
    async () => {
      await call('stop')
      if (busy) note('正在停止后续操作…')
    },
    '停止等待和后续操作，正在进行的手势会正常结束',
  )
  const execute = button('执行', async () => {
    const actions = editing ? JSON.parse(editor.value) : steps
    if (!editing && ![...main.querySelectorAll('input')].every((n) => n.reportValidity())) return
    busy = true
    render()
    note('正在执行…')
    try {
      const { completed: done, stopped } = await call('run', { steps: actions })
      note(
        (stopped ? '已停止 · ' : '') +
          '已完成 ' +
          done.length +
          ' 步' +
          (done.some((s) => s.type === 'wake' && !s.sent) ? ' · 设备已亮屏，跳过唤醒' : ''),
      )
    } catch (error) {
      const receipt = error.details
      if (!receipt?.delivery) throw error
      const delivery = receipt.delivery === 'not_sent' ? '未发送' : '发送结果未知'
      const skipped = receipt.completed.filter(s => s.type === 'wake' && !s.sent).length
      note('已完成 ' + receipt.completed.length + ' 步' + (skipped ? '（含跳过唤醒 ' + skipped + ' 次）' : '') +
        ' · ' + error.message + '（' + delivery + '）', true)
    } finally {
      busy = false
      if (execute.isConnected) render()
    }
  })
  execute.className = 'primary'
  tools.append(type, add, json, cancel, execute, stop)
  function sample(type) {
    const [w, h] = display.size
    const x = Math.floor(w / 2),
      y = Math.floor(h / 2)
    return {
      type,
      ...{
        wake: {},
        delay: { duration_ms: 300 },
        tap: { x, y, duration_ms: 100 },
        swipe: { x, y, to_x: x, to_y: Math.floor(y / 2), duration_ms: 300 },
        button: { button: display.buttons[0], duration_ms: 100 },
        crown: { steps: 1 },
      }[type],
    }
  }
  function render() {
    stop.hidden = !busy
    execute.hidden = busy
    add.hidden = type.hidden = editing
    json.textContent = editing ? '应用到列表' : 'JSON'
    cancel.hidden = !editing
    type.disabled = add.disabled = cancel.disabled = json.disabled = editor.disabled = busy || !display
    execute.disabled = busy || !display || (!editing && !steps.length)
    if (editing) return main.replaceChildren(editor)
    main.replaceChildren()
    if (!display) return
    if (!steps.length)
      main.append(small('从左上角添加操作，或在 JSON 中粘贴动作数组。坐标为设备像素，等待使用宿主时间。'))
    steps.forEach((s, i) => {
      const group = el('section', { className: 'actions' }, el('b', {}, i + 1 + '. ' + names[s.type]))
      if (s.type === 'button') {
        const key = select(
          Object.fromEntries(display.buttons.map((k) => [k, buttons[k]])),
          '设备按键',
          (value) => (s.button = value),
        )
        key.value = s.button
        group.append(key)
      }
      for (const name of Object.keys(sample(s.type))) {
        if (!(name in fields)) continue
        const [w, h] = display.size
        const max = {
          x: w - 1,
          y: h - 1,
          to_x: w - 1,
          to_y: h - 1,
          duration_ms: s.type === 'delay' ? 4294967295 : 10000,
          steps: 64,
        }
        const n = number(
          s[name] ?? (name === 'duration_ms' && s.type !== 'delay' ? sample(s.type)[name] : ''),
          name === 'steps' ? -64 : name === 'duration_ms' && s.type !== 'delay' ? 1 : 0,
          max[name],
        )
        n.oninput = () => {
          s[name] = n.valueAsNumber
        }
        group.append(field(fields[name], n))
      }
      function move(to) {
        steps.splice(i, 1)
        steps.splice(to, 0, s)
        render()
      }
      const up = button('↑', () => move(i - 1), '上移'),
        down = button('↓', () => move(i + 1), '下移')
      up.disabled = i === 0
      down.disabled = i === steps.length - 1
      group.append(
        row(
          up,
          down,
          button(
            '×',
            () => {
              steps.splice(i, 1)
              render()
            },
            '删除操作',
          ),
        ),
      )
      if (busy) group.inert = true
      main.append(group)
    })
  }
  render()
  void run(async () => {
    display = await call('display')
    for (const option of type.options)
      option.disabled =
        (option.value === 'button' && !display.buttons.length) || (option.value === 'crown' && !display.crown)
    render()
    note(display.size.join(' × ') + ' · 设备像素')
  })
})
