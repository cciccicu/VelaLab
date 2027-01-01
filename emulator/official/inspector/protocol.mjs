import { Events } from '../events.mjs'

// One transport batch can contain a matching result followed by an app
// exit and restart. A resolved promise cannot be rejected retroactively.
// Check the issuing lifetime when delivering success, never on failure.
function currentResult(lifetime, result) {
  lifetime.throwIfAborted()
  return result
}

// Only for an observer already bound to a running app. Connection setup
// and raw event history must still accept notifications before attachment.
export async function waitForAppEvent(events, lifetime, test, { after, timeout, signal }) {
  const stop = signal ? AbortSignal.any([lifetime, signal]) : lifetime
  const result = await events.wait(test, { after, timeout, signal: stop })
  return currentResult(lifetime, result)
}

// The SDK multiplexes lifecycle events, CDP notifications and replies.
// Requests are valid only for the selected app in the current connection.
export class Inspector {
  events = new Events(1024)
  changes = new Events(64)
  #next = 0
  #pending = new Map()
  #subscribed = false
  #started = false
  #ended = false
  #connectionFailure
  #lifetime = new AbortController()
  #send
  #shutdown
  #closing
  #session

  constructor(target, send, shutdown, session, transport = 'mqtt') {
    this.target = target
    this.transport = transport
    this.#send = send
    this.#shutdown = shutdown
    this.#session = session
  }

  selectTarget(target) {
    if (target === this.target) return
    if (this.ready) throw new Error('请先停止已连接调试通道的快应用 ' + this.target)
    this.target = target
  }

  attachedTo(session, target) {
    return !!session && this.#session === session && this.target === target && this.ready
  }

  get ready() {
    return this.#subscribed && this.#started && !this.#closing
  }

  // An observer must never continue across a restart that can reuse a
  // node, debugger object or network request id from the previous app.
  get lifetime() {
    return this.#lifetime.signal
  }

  subscribed() {
    this.#ended = false
    this.#connectionFailure = undefined
    this.#subscribed = true
    this.changes.append({ ready: this.ready, subscribed: true, lifetime: this.lifetime })
  }

  // MQTT announces App.started. Direct CDP sends script notifications
  // instead. Each transport must verify the identity it actually receives.
  started(target) {
    if (target !== this.target) {
      this.detached(new Error('当前调试应用与选择不符'), false)
      return
    }
    if (!this.#started) this.#lifetime = new AbortController()
    this.#ended = false
    this.#started = true
    this.changes.append({ ready: this.ready, started: true, lifetime: this.lifetime })
  }

  receive(message) {
    const { method, data, id } = message
    if (method === 'App.started') this.started(data?.packagename)
    if (!this.#started) return
    // Miwear can keep the MQTT subscription across application processes.
    // Its App.closed explicitly names the package. Do not carry an object
    // id, paused frame or pending request into the next App.started.
    if (method === 'App.closed' || method === 'App.stopped') {
      const unscopedStop = method === 'App.stopped' && data?.packagename == null
      if (!unscopedStop && data?.packagename !== this.target) return
      this.events.append(message)
      this.detached(new Error('被调试快应用已退出'), false)
      return
    }
    if (id != null) {
      const pending = this.#pending.get(id)
      if (!pending) return
      if (message.error) {
        pending.reject(new Error(`${pending.method} ${message.error.code}: ${message.error.message}`))
      } else {
        pending.resolve(message.result)
      }
    } else if (method) {
      this.events.append(message)
    }
  }

  detached(error, disconnected = true) {
    // AMS can report destroyed before the old MQTT socket closes. That
    // late disconnect belongs to the previous app, not a new launch wait.
    const previous = disconnected && this.#ended
    // A transport can fail during the initial build or installation,
    // before the caller enters attached(). Do not turn that into a timeout.
    if (disconnected && !previous) this.#connectionFailure ??= error
    if (!disconnected && this.#started) this.#ended = true
    if (disconnected) this.#subscribed = false
    this.#started = false
    this.#lifetime.abort(error)
    for (const pending of this.#pending.values()) pending.reject(error)
    this.changes.append({ ready: false, error, previous })
  }

  async attached({ timeout = 30000, signal } = {}) {
    signal?.throwIfAborted()
    if (this.#closing) throw new Error('Inspector 已关闭')
    if (this.#connectionFailure) throw this.#connectionFailure
    if (!this.ready) {
      const { value } = await this.changes.wait(change => change.ready || (change.error && !change.previous),
        { timeout, signal })
      if (value.error) throw value.error
      // The first matching app can exit and be replaced before this
      // continuation runs, even when both have the same package name.
      value.lifetime.throwIfAborted()
    }
    if (!this.ready) throw new Error('调试应用已断开')
    return this.target
  }

  async request(method, params = {}, { timeout = 10000, signal } = {}) {
    signal?.throwIfAborted()
    if (!this.ready) throw new Error('调试应用尚未连接')
    const lifetime = this.lifetime
    const id = ++this.#next
    const response = Promise.withResolvers()
    this.#pending.set(id, { method, ...response })
    const timer = setTimeout(() => response.reject(new Error(`${method} 未收到回复 (${timeout} ms)`)), timeout)
    const abort = () => response.reject(signal.reason)
    signal?.addEventListener('abort', abort, { once: true })
    try {
      this.#send({ id, method, params }).catch(response.reject)
      return currentResult(lifetime, await response.promise)
    } finally {
      this.#pending.delete(id)
      clearTimeout(timer)
      signal?.removeEventListener('abort', abort)
    }
  }

  async notify(method, params, { numbered = false } = {}) {
    if (!this.ready) throw new Error('调试应用尚未连接')
    const lifetime = this.lifetime
    const message = { method, params }
    if (numbered) message.id = ++this.#next
    await this.#send(message)
    lifetime.throwIfAborted()
  }

  close() {
    if (!this.#closing) {
      const error = new Error('Inspector 已关闭')
      this.detached(error)
      this.events.end(error)
      this.changes.end(error)
      this.#closing = this.#shutdown()
    }
    return this.#closing
  }
}
