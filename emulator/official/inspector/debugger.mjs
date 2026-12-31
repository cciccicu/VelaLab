import { waitForAppEvent } from './protocol.mjs'
import { observeSources } from './sources.mjs'

/**
 * 在当前脚本的生成位置设断点，等待命中后从该暂停帧读取变量。
 * 调用方应在触发输入前保存 events.cursor，传给 paused({ after })。
 * 断点属于应用运行时，继续执行后须丢弃原调用帧及对应的远端对象。
 */
export async function observeDebugger(inspector, options) {
  const { lifetime, events } = inspector
  if (inspector.transport !== 'websocket') await inspector.request('Runtime.enable', {}, options)
  lifetime.throwIfAborted()
  const sources = await observeSources(inspector, options)
  const owned = new Set()
  let stepping = false

  async function breakpoint({ scriptId, lineNumber, columnNumber = 0 }, requestOptions) {
    const script = sources.scripts().find(s => s.scriptId === scriptId)
    if (!script?.url) throw new Error('请指定已加载的脚本')
    if (![lineNumber, columnNumber].every(n => Number.isSafeInteger(n) && n >= 0)) {
      throw new RangeError('断点行列无效')
    }
    const result = await inspector.request('Debugger.setBreakpointByUrl',
      { url: script.url, lineNumber, columnNumber, condition: '' }, requestOptions)
    if (!result?.breakpointId) throw new Error('调试器未返回断点编号')
    owned.add(result.breakpointId)
    return result
  }

  async function remove(breakpointId, requestOptions) {
    lifetime.throwIfAborted()
    if (!owned.has(breakpointId)) throw new Error('此会话没有该断点')
    await inspector.request('Debugger.removeBreakpoint', { breakpointId }, requestOptions)
    owned.delete(breakpointId)
  }

  async function paused({ after = events.cursor, signal, timeout } = {}) {
    const { cursor, value: { params } } = await waitForAppEvent(events, lifetime,
      event => event.method === 'Debugger.paused', { after, timeout, signal })
    function current() {
      lifetime.throwIfAborted()
      const history = events.read(cursor)
      if (stepping || history.missed || history.entries.some(event =>
        event.method === 'Debugger.resumed' || event.method === 'Debugger.paused')) {
        throw new Error('调用帧已失效')
      }
    }
    async function transition(method, args, requestOptions = {}) {
      current()
      stepping = true
      const before = events.cursor
      try {
        const { timeout, signal } = requestOptions
        const resumed = () => waitForAppEvent(events, lifetime,
          event => event.method === 'Debugger.resumed', { after: before, timeout, signal })
        if (inspector.transport === 'websocket') {
          // PRE reports transitions as events without replying to stepOver.
          // A fresh pause is valid only after this resume was observed.
          signal?.throwIfAborted()
          await inspector.notify(method, args, { numbered: true })
          const event = await resumed()
          if (method === 'Debugger.stepOver') return await paused({ ...requestOptions, after: event.cursor })
          return event
        }
        await inspector.request(method, args, requestOptions)
        if (method === 'Debugger.stepOver') return await paused({ ...requestOptions, after: before })
        return await resumed()
      } finally {
        stepping = false
      }
    }
    return {
      cursor, reason: params.reason, frames: params.callFrames,
      async variables(frame = 0, scope = 'local', requestOptions) {
        current()
        const item = params.callFrames[frame]?.scopeChain.find(entry => entry.type === scope)
        const objectId = item?.object?.objectId
        if (!objectId) throw new Error('调用帧没有该作用域')
        const { result } = await inspector.request('Runtime.getProperties', {
          objectId, ownProperties: true, accessorPropertiesOnly: false, generatePreview: true,
          nonIndexedPropertiesOnly: false
        }, requestOptions)
        current()
        return result
      },
      stepOver: opts => transition('Debugger.stepOver', { skipList: [] }, opts),
      resume: opts => transition('Debugger.resume', { terminateOnResume: false }, opts)
    }
  }

  return { sources, breakpoint, remove, paused }
}
