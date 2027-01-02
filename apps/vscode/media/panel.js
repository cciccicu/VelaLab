// One module per contributed view. Keep the page mounted when the view is
// collapsed, but suspend live reads and discard replies from previous sessions.
const host = acquireVsCodeApi()
export const tools = document.querySelector('header')
export const main = document.querySelector('main')
const footer = document.querySelector('footer')
const pending = new Map()
let seq = 0
export let context = {}
let instance
export function el(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  Object.assign(node, props)
  node.append(...children)
  return node
}
export const row = (...children) => el('div', { className: 'row' }, ...children)
export const small = (text) => el('small', {}, text)
export const field = (name, input) => el('label', {}, name, input)
export const input = (placeholder, value = '', type = 'text') =>
  el('input', { placeholder, value, type, title: placeholder })
export function number(value, min, max, step = 1) {
  return el('input', { type: 'number', value, min, max, step, required: true })
}
export function select(entries, title, onchange) {
  const box = el('select', { title, ariaLabel: title })
  for (const [value, text] of Object.entries(entries)) box.append(el('option', { value }, text))
  if (onchange) box.onchange = () => run(() => onchange(box.value))
  return box
}
export function note(text = '', error = false) {
  footer.textContent = text
  footer.className = error ? 'error' : ''
}
export function call(op, data = {}) {
  const id = ++seq
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject })
    host.postMessage({ type: 'call', epoch: context.epoch, seq: id, op, data })
  })
}
export async function run(action, button) {
  const session = context.epoch
  if (button) button.disabled = true
  note()
  try {
    await action()
  } catch (error) {
    if (session === context.epoch) note(error.message, true)
  } finally {
    if (button) button.disabled = false
  }
}
export function button(text, action, title = text) {
  const b = el('button', { title, type: 'button' }, text)
  b.onclick = () => run(action, b)
  return b
}
export function copy(text) {
  return call('copy', { text }).then(() => note('已复制'))
}
export function poll(read, interval) {
  let timer,
    version = 0
  const stop = () => {
    clearTimeout(timer)
    version++
  }
  function start() {
    stop()
    if (document.hidden) return
    const current = version
    const valid = () => current === version
    async function next() {
      try {
        const more = await read(valid)
        if (valid() && more !== false) {
          const delay = typeof more === 'number' && more > 0 ? more : interval
          timer = setTimeout(next, delay)
        }
      } catch (error) {
        if (valid()) note(error.message, true)
      }
    }
    void next()
  }
  return { start, stop }
}
export function mount(create, blocked = (s) => (!s.running ? '设备已关机' : !s.ready ? '设备正在启动' : '')) {
  let reason
  function sync(next) {
    const hint =
      next.error || (!next.name ? '请选择设备' : next.running == null ? '正在连接设备…' : blocked(next))
    const reset = context.epoch !== next.epoch || reason !== hint
    context = next
    if (reset) {
      instance?.dispose?.()
      instance = undefined
      for (const p of pending.values()) p.reject(new Error('设备状态已变化'))
      pending.clear()
      main.className = ''
      tools.replaceChildren()
      main.replaceChildren()
      note()
      reason = hint
      if (hint) main.append(el('div', { className: 'empty' }, hint))
      else instance = create()
    }
    instance?.update?.(next, reset)
  }
  window.addEventListener('message', ({ data }) => {
    if (data.type === 'context') sync(data)
    if (data.type === 'reply' && data.epoch === context.epoch) {
      const task = pending.get(data.seq)
      if (!task) return
      pending.delete(data.seq)
      if (data.error) task.reject(Object.assign(new Error(data.error), { details: data.details }))
      else task.resolve(data.value)
    }
  })
  document.addEventListener('visibilitychange', () => instance?.visible?.(!document.hidden))
  host.postMessage({ type: 'ready' })
}
