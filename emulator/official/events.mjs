// Bounded history shared by process logs and Inspector notifications. A
// command captures the cursor *before* sending, then waits after the reply.
export class Events {
  #entries
  #cursor = 0
  #waiters = new Set()
  #end

  constructor(capacity) {
    if (!Number.isSafeInteger(capacity) || capacity < 1) throw new RangeError('事件容量无效')
    this.#entries = new Array(capacity)
  }

  get cursor() {
    return this.#cursor
  }

  append(value) {
    if (this.#end) return
    const cursor = ++this.#cursor
    this.#entries[cursor % this.#entries.length] = value
    for (const waiter of this.#waiters) waiter.accept(value, cursor)
  }

  read(after = 0, limit = this.#entries.length) {
    if (!Number.isSafeInteger(limit) || limit < 1) throw new RangeError('日志条数必须为正整数')
    if (!Number.isSafeInteger(after) || after < 0 || after > this.#cursor) throw new RangeError('事件游标无效')
    const start = Math.max(after, this.#cursor - this.#entries.length)
    const cursor = Math.min(this.#cursor, start + limit)
    const entries = []
    for (let pos = start + 1; pos <= cursor; pos++) {
      entries.push(this.#entries[pos % this.#entries.length])
    }
    return { cursor, missed: start - after, entries }
  }

  async wait(test, { after = this.#cursor, timeout = 10000, signal } = {}) {
    signal?.throwIfAborted()
    const { missed, entries } = this.read(after)
    if (missed) throw new Error(`等待期间已丢失 ${missed} 项事件`)
    for (const value of entries) {
      after++
      if (test(value)) return { cursor: after, value }
    }
    if (this.#end) throw this.#end
    return new Promise((resolve, reject) => {
      const finish = (callback, result) => {
        this.#waiters.delete(waiter)
        clearTimeout(timer)
        signal?.removeEventListener('abort', abort)
        callback(result)
      }
      const abort = () => finish(reject, signal.reason)
      const waiter = {
        accept(value, cursor) {
          try {
            if (test(value)) finish(resolve, { cursor, value })
          } catch (error) {
            finish(reject, error)
          }
        },
        reject: reason => finish(reject, reason)
      }
      const timer = setTimeout(() => finish(reject, new Error(`等待事件超时 (${timeout} ms)`)), timeout)
      this.#waiters.add(waiter)
      signal?.addEventListener('abort', abort, { once: true })
    })
  }

  end(reason = new Error('事件流已关闭')) {
    this.#end ??= reason
    for (const waiter of this.#waiters) waiter.reject(this.#end)
  }
}
