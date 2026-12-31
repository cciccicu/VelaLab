import assert from 'node:assert/strict'
import test from 'node:test'
import { observeDebugger } from '../inspector/debugger.mjs'
import { Events } from '../events.mjs'

test('receive early pause notifications, read only a live scope and confirm resume', async () => {
  const events = new Events(20)
  const lifetime = new AbortController()
  const pause = lineNumber => events.append({
    method: 'Debugger.paused',
    params: {
      reason: 'other',
      callFrames: [{
        functionName: 'press', location: { scriptId: '2', lineNumber },
        scopeChain: [{ type: 'local', object: { objectId: 'local' } }]
      }]
    }
  })
  const debuggerClient = await observeDebugger({
    events, lifetime: lifetime.signal,
    async request(method, params) {
      switch (method) {
        case 'Runtime.enable': break
        case 'Debugger.enable':
          events.append({ method: 'Debugger.scriptParsed', params: { scriptId: '2', url: 'file://pages/index/index.js' } })
          break
        case 'Debugger.setBreakpointByUrl':
          assert.equal(params.url, 'file://pages/index/index.js')
          return { breakpointId: 'bp', locations: [{ lineNumber: 10 }] }
        case 'Runtime.getProperties':
          assert.equal(params.objectId, 'local')
          return { result: [{ name: 'key', value: { type: 'string', value: '1' } }] }
        case 'Debugger.stepOver':
          events.append({ method: 'Debugger.resumed' })
          pause(11)
          break
        case 'Debugger.resume': events.append({ method: 'Debugger.resumed' }); break
        case 'Debugger.removeBreakpoint': assert.equal(params.breakpointId, 'bp'); break
        default: assert.fail(method)
      }
    }
  })
  await assert.rejects(debuggerClient.breakpoint({ scriptId: '3', lineNumber: 10 }), /脚本/)
  const { breakpointId } = await debuggerClient.breakpoint({ scriptId: '2', lineNumber: 10 })
  const after = events.cursor
  pause(10)
  const frame = await debuggerClient.paused({ after })
  assert.equal((await frame.variables())[0].value.value, '1')
  await assert.rejects(frame.variables(3), /作用域/)
  const next = await frame.stepOver()
  assert.equal(next.frames[0].location.lineNumber, 11)
  await assert.rejects(frame.variables(), /失效/)
  await next.resume()
  await assert.rejects(next.resume(), /失效/)
  await debuggerClient.remove(breakpointId)
  await assert.rejects(debuggerClient.remove(breakpointId), /断点/)
})

test('direct CDP confirms step and resume using ordered transition events', async () => {
  const events = new Events(20)
  const lifetime = new AbortController()
  const pause = lineNumber => events.append({ method: 'Debugger.paused', params: {
    callFrames: [{ functionName: 'press', location: { scriptId: '2', lineNumber } }]
  } })
  const calls = []
  const debug = await observeDebugger({
    events, lifetime: lifetime.signal, transport: 'websocket',
    async request(method) { assert.equal(method, 'Debugger.enable') },
    async notify(method, _, options) {
      assert.equal(options.numbered, true)
      calls.push(method)
      if (method === 'Debugger.stepOver') pause(225)
      events.append({ method: 'Debugger.resumed' })
      if (method === 'Debugger.stepOver') pause(227)
    }
  })
  pause(225)
  const first = await debug.paused({ after: 0 })
  const second = await first.stepOver()
  assert.equal(second.frames[0].location.lineNumber, 227)
  await assert.rejects(first.variables(), /失效/)
  await second.resume()
  await assert.rejects(second.resume(), /失效/)
  assert.deepEqual(calls, ['Debugger.stepOver', 'Debugger.resume'])
})
