// The extension binds every action to the displayed device. Coordinates are
// always measured inside the actual screen, independently of the case and zoom.
const vscode = acquireVsCodeApi()
const find = (selector) => document.querySelector(selector)
const stage = find('#stage')
const glass = find('#glass')
const screenImage = find('#screen')
const shell = find('#skin')
const toolbar = find('aside')
const overlay = find('#overlay')
const action = find('#action')
const mark = find('#mark')
const notice = find('#notice')
const picker = find('#pick')
const names = { home: '主键', down: '下键', sport: '运动键' }
const prefs = vscode.getState() ?? { skin: true }
let id, state, display, skin, token, disconnected, pointer
let zoom = null
let picking = false
const send = (type, extra = {}) => vscode.postMessage({ type, id, session: state?.session, ...extra })
const input = (kind, value = {}) => send('input', { token, event: { kind, ...value } })

for (const button of document.querySelectorAll('button[title]')) button.ariaLabel = button.title

function layout() {
  if (!display || !stage.clientWidth || !stage.clientHeight) return
  const [w, h] = display.size
  const body = (prefs.skin && skin) || { width: w, height: h, x: 0, y: 0 }
  const fit = Math.min(stage.clientWidth / body.width, stage.clientHeight / body.height)
  const max = Math.min(stage.clientWidth / w, stage.clientHeight / h)
  const scale = Math.min(max, zoom ?? fit)
  const size = (width, height) => ({ width: width * scale + 'px', height: height * scale + 'px' })
  Object.assign(find('#body').style, size(body.width, body.height))
  Object.assign(glass.style, size(w, h), {
    left: body.x * scale + 'px',
    top: body.y * scale + 'px',
    borderRadius: display.radius * scale + 'px',
  })
  shell.hidden = !prefs.skin || !skin
  find('#case').hidden = !skin
  find('#case').ariaPressed = String(prefs.skin)
  find('#zoom').textContent = Math.round(scale * 100) + '%'
  const min = Math.min(fit, 0.2)
  find('#smaller').disabled = scale <= min
  find('#larger').disabled = scale >= max
  find('#smaller').onclick = () => {
    zoom = Math.max(min, scale / 1.2)
    layout()
  }
  find('#larger').onclick = () => {
    zoom = Math.min(max, scale * 1.2)
    layout()
  }
}
new ResizeObserver(layout).observe(stage)
find('#zoom').onclick = () => {
  zoom = 1
  layout()
}
find('#fitScreen').onclick = () => {
  zoom = null
  layout()
}
find('#case').onclick = () => {
  prefs.skin = !prefs.skin
  vscode.setState(prefs)
  zoom = null
  layout()
}
function showError(detail) {
  find('#notice span').textContent = detail
  notice.hidden = false
}
find('#notice button').onclick = () => {
  notice.hidden = true
}
find('#select').onclick = () => send('select')
find('#switch').onclick = () => send(state?.running ? 'stop' : 'start')
find('#wake').onclick = () => send('wake')
find('#capture').onclick = () => send('screenshot')
function pick(active) {
  picking = active
  picker.ariaPressed = String(active)
  screenImage.classList.toggle('pick', active)
}
picker.onclick = () => pick(!picking)
window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') pick(false)
})

function message(text = '', label = '', command = '') {
  overlay.hidden = !text && !label
  find('#overlay span').textContent = text
  action.hidden = !label
  action.textContent = label
  action.onclick = () => send(command)
}

function render() {
  const running = state?.running
  const off = state?.screen === 'off'
  const idle = state?.screen === 'always_on'
  const visible = running && state.screen && !off && !state.fault
  const power = find('#switch')
  power.ariaLabel = power.title = running ? '关机' : '开机'
  power.disabled = !state
  find('#wake').disabled = !running
  find('#capture').disabled = !running
  picker.disabled = !visible || idle || !state.ready || !!disconnected || screenImage.hidden
  for (const key of find('#keys').children) key.disabled = !running
  if (picker.disabled) pick(false)
  if (!visible) {
    release()
    token = undefined
    screenImage.hidden = true
    mark.hidden = true
  }
  overlay.classList.toggle('empty', !id)
  find('#status').textContent = !state
    ? ''
    : !running
      ? '已关机'
      : state.fault
        ? '异常'
        : !state.ready
          ? '启动中'
          : off
            ? '已熄屏'
            : idle
              ? '息屏显示'
              : '运行中'
  if (!id) message('选择已有设备，或新建一台模拟器。', '选择设备', 'select')
  else if (!state) message('正在连接…')
  else if (!running) message('', '开机', 'start')
  else if (state.fault) message(state.fault, '刷新状态', 'refresh')
  else if (off && state.ready) message('', '唤醒', 'wake')
  else if (disconnected) message(disconnected, '重连画面', 'reconnect')
  else if (screenImage.hidden) message(state.ready ? '正在接收画面…' : '正在启动…')
  else message()
}

function keys() {
  const buttons = display.buttons.map((button) => {
    const key = document.createElement('button')
    key.ariaLabel = key.title = names[button] + '（支持长按）'
    key.innerHTML = `<svg><use href="#${button}"/></svg>`
    let start
    key.onpointerdown = (e) => {
      if (e.button !== 0) return
      key.setPointerCapture(e.pointerId)
      start = performance.now()
    }
    key.onpointerup = (e) => {
      if (e.button !== 0 || start == null) return
      send('key', { button, duration: Math.round(Math.min(10000, Math.max(100, performance.now() - start))) })
      start = undefined
    }
    key.onpointercancel = () => {
      start = undefined
    }
    key.onclick = (e) => {
      if (!e.detail) send('key', { button, duration: 100 })
    }
    return key
  })
  find('#keys').replaceChildren(...buttons)
}

function coords(e) {
  const r = glass.getBoundingClientRect()
  const [w, h] = display.size
  return [
    Math.max(0, Math.min(w - 1, Math.floor(((e.clientX - r.left) * w) / r.width))),
    Math.max(0, Math.min(h - 1, Math.floor(((e.clientY - r.top) * h) / r.height))),
  ]
}
function release(e) {
  if (pointer == null || (e && pointer !== e.pointerId)) return
  pointer = undefined
  input('up')
}
glass.onpointerdown = (e) => {
  if (e.button !== 0 || pointer != null || !token || screenImage.hidden || !display) return
  const xy = coords(e)
  if (picking) {
    send('pick', { xy })
    pick(false)
    return
  }
  glass.setPointerCapture(e.pointerId)
  pointer = e.pointerId
  input('down', { xy })
}
glass.onpointermove = (e) => {
  if (pointer === e.pointerId) input('move', { xy: coords(e) })
}
glass.onpointerup = glass.onpointercancel = glass.onlostpointercapture = release
glass.oncontextmenu = (e) => e.preventDefault()
glass.onwheel = (e) => {
  if (!token || !display?.crown || !e.deltaY) return
  e.preventDefault()
  input('wheel', { steps: Math.sign(e.deltaY) })
}
window.addEventListener('blur', () => release())

function highlight(bounds) {
  mark.hidden = !bounds || !display || state?.screen !== 'awake'
  if (mark.hidden) return
  const [l, t, r, b] = bounds
  const [w, h] = display.size
  Object.assign(mark.style, {
    left: (100 * l) / w + '%',
    top: (100 * t) / h + '%',
    width: (100 * (r - l + 1)) / w + '%',
    height: (100 * (b - t + 1)) / h + '%',
  })
}

window.addEventListener('message', ({ data }) => {
  switch (data.type) {
    case 'reset':
      id = data.id
      display = skin = state = token = pointer = disconnected = undefined
      zoom = null
      stage.hidden =
        toolbar.hidden =
        find('footer').hidden =
        notice.hidden =
        mark.hidden =
        screenImage.hidden =
          true
      screenImage.removeAttribute('src')
      shell.removeAttribute('src')
      break
    case 'display':
      display = data.display
      stage.hidden = toolbar.hidden = find('footer').hidden = false
      keys()
      layout()
      render()
      break
    case 'skin':
      skin = data.skin
      if (skin) shell.src = skin.body
      layout()
      break
    case 'state':
      if (id !== data.id) {
        stage.hidden = toolbar.hidden = find('footer').hidden = true
        display = skin = token = pointer = undefined
      }
      id = data.id
      find('#select b').textContent = data.name || '选择设备'
      if (state?.session !== data.state?.session) disconnected = undefined
      state = data.state
      render()
      if (!data.available) message('需要安装 VelaLab 核心组件', '重新检测', 'refresh')
      else if (data.error) message(data.error, '重新连接', 'refresh')
      break
    case 'mark':
      highlight(data.bounds)
      break
    case 'begin':
      disconnected = pointer = undefined
      token = data.token
      screenImage.hidden = true
      render()
      break
    case 'frame':
      if (token !== data.token) break
      screenImage.onload = () => {
        if (token !== data.token) return
        if (screenImage.hidden) {
          screenImage.hidden = false
          render()
        }
        requestAnimationFrame(() => {
          if (token === data.token) input('painted')
        })
      }
      screenImage.onerror = () => {
        if (token !== data.token) return
        disconnected = '无法显示画面'
        render()
      }
      screenImage.src = 'data:image/png;base64,' + data.png
      break
    case 'error':
      showError(data.detail)
      break
    case 'disconnected':
      disconnected = data.detail
      token = pointer = undefined
      screenImage.hidden = true
      render()
      break
  }
})
send('ready')
