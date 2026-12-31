import { waitForAppEvent } from './protocol.mjs'

// Runtime arguments are typed remote objects. The runtime may encode a
// numeric value as a string and may return no stack frames; keep both facts.
const methods = new Set(['Runtime.consoleAPICalled', 'Runtime.exceptionThrown', 'Console.messageAdded'])

/**
 * 在 inspector.attached() 后调用。read() 保留原始参数和调用栈。
 * const js = await observeConsole(inspector)
 * const pressed = await js.wait(e => e.params?.args?.[0]?.value === 'Pressed')
 * const newer = js.read(pressed.cursor)
 * 旧版 JS 运行时可能不给出调用栈，不根据日志文本猜测源文件位置。
 */
export async function observeConsole(inspector, options) {
  const { events, lifetime } = inspector
  const start = events.cursor
  if (inspector.transport === 'websocket') {
    // PRE sends console events in response, but no reply for this id.
    // Keep the request numbered and require the separate Console.enable.
    options?.signal?.throwIfAborted()
    await inspector.notify('Runtime.enable', {}, { numbered: true })
  } else {
    await inspector.request('Runtime.enable', {}, options)
  }
  lifetime.throwIfAborted()
  await inspector.request('Console.enable', {}, options)
  return {
    read(after = start) {
      lifetime.throwIfAborted()
      if (after < start) throw new RangeError('游标早于 Console 的开始时间')
      const log = events.read(after)
      return { ...log, entries: log.entries.filter(event => methods.has(event.method)) }
    },
    wait(test, { after = start, timeout, signal } = {}) {
      if (after < start) throw new RangeError('游标早于 Console 的开始时间')
      return waitForAppEvent(events, lifetime, event => methods.has(event.method) && test(event),
        { after, timeout, signal })
    }
  }
}
