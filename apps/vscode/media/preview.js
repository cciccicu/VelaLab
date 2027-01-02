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
const mover = find('#pan')
const names = { home: '主键', down: '下键', sport: '运动键' }
const prefs = vscode.getState() ?? { skin: true }
let id, state, display, skin, token, disconnected, pointer
const views = (prefs.views ??= {})
let pan
const camera = () => (views[id] ??= { zoom: null, x: 0, y: 0 })
let scale = 1
const clamp = (n, limit) => Math.max(-limit, Math.min(n, limit))
let picking = false
const send = (type, extra = {}) => vscode.postMessage({ type, id, session: state?.session, ...extra })
const input = (kind, value = {}) => send('input', { token, event: { kind, ...value } })

for (const button of document.querySelectorAll('button[title]')) button.ariaLabel = button.title

function layout() {
  if (!display || !stage.clientWidth || !stage.clientHeight) return
  const [w, h] = display.size
  const body = (prefs.skin && skin) || { width: w, height: h, x: 0, y: 0 }
  const fit = Math.min(stage.clientWidth / body.width, stage.clientHeight / body.height)
  const view = camera()
  scale = view.zoom ?? fit
  const x = clamp(view.x * scale, Math.max(0, (body.width * scale - stage.clientWidth) / 2))
  const y = clamp(view.y * scale, Math.max(0, (body.height * scale - stage.clientHeight) / 2))
  const frame = find('#body')
  frame.style.left = stage.clientWidth / 2 + x + 'px'
  frame.style.top = stage.clientHeight / 2 + y + 'px'
  const size = (width, height) => ({ width: width * scale + 'px', height: height * scale + 'px' })
  Object.assign(frame.style, size(body.width, body.height))
  Object.assign(glass.style, size(w, h), {
    left: body.x * scale + 'px',
    top: body.y * scale + 'px',
    borderRadius: display.radius * scale + 'px',
  })
  shell.hidden = !prefs.skin || !skin
  find('#case').hidden = !skin
  find('#case').ariaPressed = String(prefs.skin)
  find('#zoom').textContent = Math.round(scale * 100) + '%'
  find('#smaller').disabled = scale <= 0.1
  find('#larger').disabled = scale >= 8
  find('#fitScreen').ariaPressed = String(view.zoom === null)
  mover.disabled = scale <= fit
  if (mover.disabled) panMode(false)
}
function setView(zoom, x = 0, y = 0) {
  if (!display) return
  views[id] = { zoom, x, y }
  layout()
  if (!pan) vscode.setState(prefs)
}
function position() {
  const frame = find('#body').getBoundingClientRect()
  const area = stage.getBoundingClientRect()
  return {
    x: (frame.left + frame.width / 2 - area.left - area.width / 2) / scale,
    y: (frame.top + frame.height / 2 - area.top - area.height / 2) / scale,
  }
}
function adjust(factor, dx = 0, dy = 0) {
  if (!display || pointer != null || pan) return
  const next = Math.min(8, Math.max(0.1, scale * factor))
  const offset = position()
  setView(next, offset.x + dx * (1 / next - 1 / scale), offset.y + dy * (1 / next - 1 / scale))
}
new ResizeObserver(layout).observe(stage)
find('#smaller').onclick = () => adjust(1 / 1.2)
find('#larger').onclick = () => adjust(1.2)
find('#zoom').onclick = () => setView(1)
find('#fitScreen').onclick = () => setView(null)
function panMode(active) {
  if (active) pick(false)
  stage.classList.toggle('pan-mode', active)
  mover.ariaPressed = String(active)
}
mover.onclick = () => panMode(mover.ariaPressed !== 'true')
find('#case').onclick = () => {
  prefs.skin = !prefs.skin
  vscode.setState(prefs)
  layout()
}
stage.addEventListener(
  'wheel',
  (e) => {
    if (!e.ctrlKey && !e.metaKey) return
    e.preventDefault()
    if (!e.deltaY) return
    const r = stage.getBoundingClientRect()
    // Trackpad pinch emits many small pixel deltas, a wheel usually emits a full step.
    const units = e.deltaMode === 0 ? 100 : e.deltaMode === 1 ? 3 : 1
    adjust(
      Math.pow(1.2, -clamp(e.deltaY / units, 1)),
      e.clientX - r.left - r.width / 2,
      e.clientY - r.top - r.height / 2,
    )
  },
  { passive: false },
)
stage.onpointerdown = (e) => {
  if (mover.disabled || pointer != null || pan) return
  if (e.button !== 1 && !(e.button === 0 && mover.ariaPressed === 'true')) return
  e.preventDefault()
  stage.setPointerCapture(e.pointerId)
  pan = { ...position(), startX: e.clientX, startY: e.clientY, pointer: e.pointerId }
  stage.classList.add('panning')
}
stage.onpointermove = (e) => {
  if (pan?.pointer === e.pointerId)
    setView(scale, pan.x + (e.clientX - pan.startX) / scale, pan.y + (e.clientY - pan.startY) / scale)
}
function endPan() {
  if (!pan) return
  pan = undefined
  stage.classList.remove('panning')
  vscode.setState(prefs)
}
stage.onlostpointercapture = (e) => {
  if (pan?.pointer === e.pointerId) endPan()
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
find('#execution').onclick = () => send(state?.paused ? 'resume' : 'pause')
find('#wake').onclick = () => send('wake')
find('#capture').onclick = () => send('screenshot')
function pick(active) {
  if (active) panMode(false)
  picking = active
  picker.ariaPressed = String(active)
  screenImage.classList.toggle('pick', active)
}
picker.onclick = () => pick(!picking)
window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    pick(false)
    panMode(false)
    endPan()
    return
  }
  if (e.ctrlKey || e.metaKey || e.altKey || !display || pointer != null || pan) return
  if (e.key === '+' || e.key === '=') adjust(1.2)
  if (e.key === '-') adjust(1 / 1.2)
  if (e.key === '0') setView(1)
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
  const execution = find('#execution')
  execution.disabled = !running || (state.official && !state.ready)
  execution.title = execution.ariaLabel = state?.paused ? '继续运行' : '暂停运行'
  execution.querySelector('path').setAttribute('d', state?.paused ? 'M6 4l13 8-13 8Z' : 'M8 5v14M16 5v14')
  find('#wake').hidden = picker.hidden = !!state?.official
  find('#wake').disabled = !running || state.paused
  find('#capture').disabled = !running || (state.official && !state.ready)
  picker.disabled = !!state?.official || !visible || state.paused || idle || !state.ready || !!disconnected || screenImage.hidden
  for (const key of find('#keys').children) key.disabled = !running || state.paused || (state.official && !state.ready)
  if (picker.disabled) pick(false)
  if (!visible || state.paused) release()
  if (!visible) {
    token = undefined
    screenImage.hidden = true
    mark.hidden = true
  }
  find('#status').textContent = !state
    ? ''
    : !running
      ? '已关机'
      : state.paused ? '已暂停'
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
  else if (state.paused) message('设备已暂停', '继续运行', 'resume')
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

function coordsAt(x, y, r) {
  const [w, h] = display.size
  return [
    Math.max(0, Math.min(w - 1, Math.floor((x * w) / r.width))),
    Math.max(0, Math.min(h - 1, Math.floor((y * h) / r.height))),
  ]
}
function coords(e) {
  const r = glass.getBoundingClientRect()
  return coordsAt(e.clientX - r.left, e.clientY - r.top, r)
}
let scrollGesture = null
let scrollCoast = null
function clearScrollCoast() {
  if (!scrollCoast) return
  clearTimeout(scrollCoast.timer)
  scrollCoast = null
}
function finishScroll(enterCoast = false, mag = 0, signX = 0, signY = 0) {
  if (!scrollGesture) return
  clearTimeout(scrollGesture.timer)
  const gestureToken = scrollGesture.token
  scrollGesture = null
  if (token && token === gestureToken) input('up')
  if (enterCoast) {
    clearScrollCoast()
    scrollCoast = {
      prevMag: mag,
      signX,
      signY,
      timer: setTimeout(clearScrollCoast, 140),
    }
  }
}
function endScroll() {
  clearScrollCoast()
  finishScroll(false)
}
function release(e) {
  if (!e) endScroll()
  if (pointer == null || (e && pointer !== e.pointerId)) return
  pointer = undefined
  input('up')
}
glass.onpointerdown = (e) => {
  if (state?.paused) return
  endScroll()
  if (e.button === 2 && !picker.disabled) {
    send('pick', { xy: coords(e) })
    pick(false)
    return
  }
  if (e.button !== 0 || pointer != null || pan || mover.ariaPressed === 'true' || !token || screenImage.hidden || !display) return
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
glass.addEventListener(
  'wheel',
  (e) => {
    if (e.ctrlKey || e.metaKey) {
      endScroll()
      return
    }
    if (state?.paused || !e.deltaX && !e.deltaY) return
    const precise =
      e.deltaMode === 0 &&
      (scrollGesture !== null ||
        scrollCoast !== null ||
        e.deltaX !== 0 ||
        !Number.isInteger(e.deltaY) ||
        Math.abs(e.deltaY) < 40)
    if (!precise) {
      endScroll()
      if (token && display?.crown && e.deltaY) {
        e.preventDefault()
        input('wheel', { steps: Math.sign(e.deltaY) })
      }
      return
    }
    if (!token || screenImage.hidden || !display || picking || pointer != null || pan) return
    e.preventDefault()
    const mag = Math.hypot(e.deltaX, e.deltaY)
    const signX = Math.sign(e.deltaX)
    const signY = Math.sign(e.deltaY)
    if (scrollCoast) {
      const reversed =
        (scrollCoast.signX !== 0 && signX !== 0 && signX !== scrollCoast.signX) ||
        (scrollCoast.signY !== 0 && signY !== 0 && signY !== scrollCoast.signY)
      const reaccelerated = mag > scrollCoast.prevMag * 1.5 + 4
      if (!reversed && !reaccelerated) {
        scrollCoast.prevMag = Math.min(scrollCoast.prevMag, mag)
        clearTimeout(scrollCoast.timer)
        scrollCoast.timer = setTimeout(clearScrollCoast, 140)
        return
      }
      clearScrollCoast()
    }
    const r = glass.getBoundingClientRect()
    if (!r.width || !r.height) return
    const now = performance.now()
    if (!scrollGesture) {
      const x = e.clientX - r.left
      const y = e.clientY - r.top
      const p = coordsAt(x, y, r)
      scrollGesture = { token, x, y, last: p, timer: 0, movedAt: now, peak: mag, prevMag: mag, decay: 0 }
      input('down', { xy: p })
    } else {
      scrollGesture.peak = Math.max(scrollGesture.peak, mag)
      if (mag <= scrollGesture.prevMag + 0.5) scrollGesture.decay += 1
      else scrollGesture.decay = 0
      scrollGesture.prevMag = mag
    }
    scrollGesture.x = Math.max(0, Math.min(r.width, scrollGesture.x - e.deltaX))
    scrollGesture.y = Math.max(0, Math.min(r.height, scrollGesture.y - e.deltaY))
    const p = coordsAt(scrollGesture.x, scrollGesture.y, r)
    if (p[0] !== scrollGesture.last[0] || p[1] !== scrollGesture.last[1]) {
      scrollGesture.last = p
      scrollGesture.movedAt = now
      input('move', { xy: p })
    }
    const edgeStalled = now - scrollGesture.movedAt > 60
    const momentumTail = scrollGesture.peak >= 12 && scrollGesture.decay >= 3 && mag < scrollGesture.peak * 0.25
    if (edgeStalled || momentumTail) {
      finishScroll(true, mag, signX, signY)
      return
    }
    clearTimeout(scrollGesture.timer)
    scrollGesture.timer = setTimeout(() => finishScroll(false), 70)
  },
  { passive: false },
)
window.addEventListener('blur', () => {
  release()
  endPan()
})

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
      endScroll()
      endPan()
      panMode(false)
      pick(false)
      id = data.id
      display = skin = state = token = pointer = disconnected = undefined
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
      find('#resolution').textContent = display.size.join(' × ')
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
      find('#select').title = [data.name, data.version, id, '选择设备'].filter(Boolean).join(' · ')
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
