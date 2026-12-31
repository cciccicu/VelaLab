import {
  mount,
  context,
  tools,
  main,
  el,
  row,
  small,
  button,
  select,
  input,
  number,
  field,
  run,
  call,
  note,
  poll,
  copy,
} from './panel.js'

const links = {
  connected: '已连接',
  connecting: '正在连接',
  disconnected: '已断开',
  lost: '连接中断',
  astrobox: 'AstroBox 接管中',
}
const sections = {
  chat: 'Interconnect',
  notice: '通知',
  weather: '天气',
  manage: '手机设置',
  events: '伴侣记录',
}
const queries = {
  Battery: '电量和充电',
  BasicStatus: '基本状态',
  Wear: '佩戴状态',
  Storage: '存储',
  Preferences: '系统偏好',
  Quiet: '勿扰模式',
  AppLayout: '应用布局',
  Vibration: '振动',
  Sports: '运动项目',
  DndSync: '勿扰同步',
  Notifications: '通知条件',
  AppOrder: '应用顺序',
}
// Preserve the local date when sending weather and notification timestamps.
function timestamp() {
  const date = new Date()
  const offset = -date.getTimezoneOffset()
  const pad = (n) => String(Math.abs(n)).padStart(2, '0')
  const local = new Date(date.getTime() + offset * 60000).toISOString().slice(0, 19)
  return local + (offset < 0 ? '-' : '+') + pad(Math.trunc(offset / 60)) + ':' + pad(offset % 60)
}
const clock = (t) => new Date(t).toLocaleTimeString()
const check = (text, checked = false) => {
  const box = el('input', { type: 'checkbox', checked })
  return [row(box, text), () => box.checked]
}
async function queue(op, args) {
  const result = await call(op, args)
  note('请求已入队 · 连接 ' + result.link + ' · 可在伴侣记录中查看回包')
  return result
}

function chat() {
  const list = el('datalist', { id: 'packages' })
  const target = input('应用包名，留空查看全部消息')
  target.setAttribute('list', list.id)
  target.className = 'grow'
  const history = el('div', { className: 'conversation' })
  const draft = el('textarea', { rows: 2, placeholder: '发送文本 · Ctrl + Enter' })
  let messages = [],
    cursor,
    missed = 0,
    apps = [],
    paused = false
  const name = () => {
    const app = target.value.trim()
    if (!app) throw new Error('请填写或选择应用包名')
    return app
  }
  async function send(file) {
    const text = draft.value
    if (!file && !text) return
    const id = await call(file ? 'file' : 'text', { package: name(), text })
    if (id == null) return
    if (!file && draft.value === text) draft.value = ''
    note('消息 #' + id + ' 已入队')
    draft.focus()
  }
  const sendButton = button('发送', () => send(false))
  sendButton.className = 'primary'
  draft.onkeydown = (e) => {
    if (e.ctrlKey && e.key === 'Enter') {
      e.preventDefault()
      sendButton.click()
    }
  }
  const peer = select(
    { connected: '手机应用已连接', disconnected: '手机应用已断开', uninstalled: '手机应用未安装' },
    '手机端应用状态',
  )
  const apply = button('发送状态', async () => {
    await call('peer', { package: name(), state: peer.value })
    note('应用状态已入队')
  })
  function options() {
    const choices = new Set([...apps, ...messages.map((m) => m.package)])
    list.replaceChildren(...Array.from(choices, (value) => el('option', { value })))
  }
  function render(force = false) {
    const follow = force || history.scrollHeight - history.clientHeight - history.scrollTop < 8
    history.replaceChildren()
    if (missed) history.append(small('较早的 ' + missed + ' 条消息已不在记录中'))
    for (const m of messages) {
      if (target.value.trim() && m.package !== target.value.trim()) continue
      const text = 'text' in m.data ? m.data.text : 'Base64 · ' + m.data.base64
      history.append(
        el(
          'section',
          {},
          row(
            small(
              clock(m.at) +
                ' · ' +
                m.package +
                ' · ' +
                (m.direction === 'to_device' ? '发往设备' : '来自设备'),
            ),
            button('复制', () => copy(text)),
          ),
          el('pre', {}, text),
        ),
      )
    }
    if (!history.childElementCount) history.append(small('暂无消息'))
    if (follow) history.scrollTop = history.scrollHeight
  }
  target.oninput = () => render(true)
  async function load() {
    apps = await call('apps')
    options()
  }
  const feed = poll(async (valid) => {
    const batch = await call('history', { cursor })
    if (!valid()) return false
    const first = !cursor
    cursor = batch.cursor
    missed += batch.missed
    if (first || batch.messages.length || batch.missed) {
      messages = messages.concat(batch.messages).slice(-500)
      options()
      render()
    }
  }, 650)
  const pause = button('暂停', () => {
    paused = !paused
    pause.textContent = paused ? '继续' : '暂停'
    if (paused) feed.stop()
    else feed.start()
  })
  const file = button('发送文件', () => send(true))
  const refresh = button('刷新应用', load)
  const view = el(
    'div',
    { className: 'stack chat' },
    row(target, list, refresh, pause),
    history,
    draft,
    row(peer, apply, file, sendButton),
  )
  return {
    view,
    start() {
      if (!apps.length) void run(load)
      if (!paused) feed.start()
    },
    stop: feed.stop,
  }
}
function notifications() {
  const source = input('来源', 'velalab'),
    id = number(1, 0, 4294967295),
    app = input('应用名', 'VelaLab')
  const title = input('标题'),
    subtitle = input('副标题'),
    text = el('textarea', { placeholder: '通知正文' })
  const key = () => ({ source: source.value, id: id.valueAsNumber })
  const send = button('发送 / 更新', () => {
    if (!id.reportValidity()) return
    return queue('post', {
      notice: {
        ...key(),
        app_name: app.value,
        title: title.value,
        subtitle: subtitle.value,
        text: text.value,
        time: timestamp(),
      },
    })
  })
  return el(
    'div',
    { className: 'stack' },
    row(field('来源', source), field('编号', id), field('应用名', app)),
    row(title, subtitle),
    text,
    row(
      send,
      button('撤回', () => queue('withdraw', key())),
    ),
    small('使用相同来源和编号更新已发送的通知。'),
  )
}
function weather() {
  const name = input('城市名称', '深圳'),
    key = input('位置标识', '101280601'),
    code = number(0, 0, 33),
    temp = number(24, -128, 127),
    humidity = number(63, 0, 100),
    uv = number(3, 0, 255),
    aqi = number(42, 0, 65535),
    air = input('空气质量', '优'),
    wind = number(90, 0, 359),
    speed = number(3, 0, 17)
  const city = () => ({ name: name.value, location_key: key.value })
  const [current, isCurrent] = check('当前位置', true)
  const unit = select({ Celsius: '摄氏度', Fahrenheit: '华氏度' }, '显示单位')
  const [alerts, isAlert] = check('天气预警', true)
  const report = button('发送当前天气', () => {
    if (![code, temp, humidity, uv, aqi, wind, speed].every((n) => n.reportValidity())) return
    return queue('weather', {
      weather: {
        ...city(),
        city: name.value,
        current_location: isCurrent(),
        published: timestamp(),
        report: {
          Current: {
            condition: +code.value,
            celsius: +temp.value,
            relative_humidity: +humidity.value,
            uv_index: +uv.value,
            pressure_pa: null,
            air: { index: +aqi.value, label: air.value },
            wind: { degrees: +wind.value, beaufort: +speed.value },
          },
        },
      },
    })
  })
  return el(
    'div',
    { className: 'stack' },
    row(name, key, current),
    row(
      button('查询城市', () => queue('cities')),
      button('添加城市', () => queue('add_city', { city: city() })),
      button('移除城市', () => queue('remove_city', { city: city() })),
    ),
    row(
      field('天气代码', code),
      field('温度 °C', temp),
      field('湿度 %', humidity),
      field('紫外线', uv),
      field('空气指数', aqi),
      field('空气质量', air),
      field('风向 °', wind),
      field('风力', speed),
      report,
    ),
    row(
      unit,
      alerts,
      button('发送设置', () => queue('set_weather_config', { unit: unit.value, alerts: isAlert() })),
      button('查询设置', () => queue('weather_config')),
    ),
  )
}
function management() {
  const query = select(queries, '查询内容')
  const layout = select({ List: '列表', Grid: '网格', GridWithText: '带文字网格' }, '应用布局')
  const configure = (setting) => queue('configure', { setting })
  const [locked, onlyLocked] = check('仅手机锁屏时')
  const [screen, auto] = check('通知亮屏')
  const wear = select({ any: '不发送佩戴条件', on: '仅佩戴时', off: '不限佩戴状态' }, '佩戴条件')
  const order = el('div')
  let requested
  function dnd(key, title) {
    const [box, read] = check(title)
    return row(
      box,
      button('发送', () => configure({ [key]: read() })),
    )
  }
  const view = el(
    'div',
    { className: 'stack' },
    row(
      query,
      button('查询', async () => {
        const sent = await queue('query', { query: query.value })
        if (query.value === 'AppOrder') {
          requested = sent
          order.replaceChildren(small('等待应用列表…'))
        }
      }),
    ),
    order,
    row(
      layout,
      button('设置布局', () => configure({ AppLayout: layout.value })),
    ),
    dnd('PhoneDnd', '手机当前勿扰'),
    dnd('SyncDnd', '设备同步手机勿扰'),
    row(
      locked,
      screen,
      wear,
      button('发送通知条件', () =>
        configure({
          Notifications: {
            auto_screen: auto(),
            only_lockscreen: onlyLocked(),
            only_wear: wear.value === 'any' ? null : wear.value === 'on',
          },
        }),
      ),
    ),
  )
  function update(event) {
    if (
      !requested ||
      event.link !== requested.link ||
      event.cursor.sequence <= requested.before.sequence ||
      event.service !== 'System' ||
      event.command !== 29
    )
      return
    const apps = event.reply?.System?.AppOrder
    if (!apps) return
    requested = undefined
    const indices = apps.map((_, i) => i)
    const draw = () => {
      order.replaceChildren()
      indices.forEach((id, i) => {
        function move(to) {
          indices.splice(i, 1)
          indices.splice(to, 0, id)
          draw()
        }
        const up = button('↑', () => move(i - 1), '上移'),
          down = button('↓', () => move(i + 1), '下移')
        up.disabled = i === 0
        down.disabled = i === indices.length - 1
        order.append(row(up, down, apps[id].name || apps[id].id))
      })
      order.append(
        button('应用顺序', async () => {
          await queue('reorder', { snapshot: event.cursor, indices })
          order.replaceChildren()
        }),
      )
    }
    draw()
  }
  return {
    view,
    update,
    clear() {
      order.replaceChildren()
      requested = undefined
    },
  }
}

mount(() => {
  const connection = small('')
  const section = select(sections, '伴侣功能', switchSection)
  const link = select(
    { builtin: '连接内置伴侣', disconnect: '断开内置伴侣', astrobox: '请求 AstroBox 接管' },
    '连接方式',
  )
  const transfer = button('执行', async () => {
    const op = link.value
    const value = await call(op)
    note(
      op === 'h4'
        ? '独占端口 127.0.0.1:' + value
        : op === 'astrobox'
          ? '已请求 AstroBox 接管，请在 AstroBox 确认连接'
          : '已执行 · ' + link.selectedOptions[0].textContent,
    )
  })
  tools.append(section, connection, link, transfer, button('刷新', switchSection))
  const conversation = chat()
  const manage = management()
  const events = el('div')
  const views = {
    chat: conversation.view,
    notice: notifications(),
    weather: weather(),
    manage: manage.view,
    events,
  }
  const reply = el('details', {}, el('summary', {}, '最近回包'), el('pre'))
  let cursor
  const reader = poll(async (valid) => {
    const batch = await call('events', { cursor })
    if (!valid()) return false
    cursor = batch.cursor
    for (const event of batch.events) {
      const text = JSON.stringify(event.reply, null, 2)
      const title = clock(event.time) + ' · ' + event.service + ' #' + event.command
      events.prepend(el('details', {}, el('summary', {}, title), el('pre', {}, text)))
      while (events.childElementCount > 150) events.lastElementChild.remove()
      reply.firstChild.textContent = '最近回包 · ' + title
      reply.lastChild.textContent = text
      manage.update(event)
    }
    if (batch.missed) note('较早的 ' + batch.missed + ' 条回包已不在记录中')
  }, 1000)
  const stop = () => {
    conversation.stop()
    reader.stop()
  }
  function switchSection() {
    stop()
    main.replaceChildren(views[section.value])
    if (!['chat', 'events'].includes(section.value)) main.append(reply)
    if (context.bluetooth !== 'connected') {
      manage.clear()
      if (section.value !== 'events') main.firstChild.inert = true
      note('请先连接内置伴侣')
      return
    }
    note()
    main.firstChild.inert = false
    if (section.value === 'chat') conversation.start()
    else reader.start()
  }
  let last
  void run(async () => {
    if ((await call('display')).xring) link.append(el('option', { value: 'h4' }, '查看独占 H4 端口'))
  })
  return {
    update(s, first) {
      connection.textContent = links[s.bluetooth] || '未连接'
      if (first || s.bluetooth !== last) {
        last = s.bluetooth
        switchSection()
      }
    },
    visible(v) {
      if (v) switchSection()
      else stop()
    },
    dispose: stop,
  }
})
