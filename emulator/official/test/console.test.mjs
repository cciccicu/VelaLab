import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'
import { observeConsole } from '../inspector/console.mjs'
import { Inspector } from '../inspector/protocol.mjs'

test('Console output keeps typed arguments and stops at the end of this JS runtime', async () => {
  const events = new Events(10)
  const controller = new AbortController()
  const sent = []
  const params = { args: [{ type: 'number', value: '1' }], stackTrace: { callFrames: [] } }
  const event = { method: 'Runtime.consoleAPICalled', params }
  events.append(event)
  const log = await observeConsole({ events, lifetime: controller.signal, request: async method => sent.push(method) })
  assert.deepEqual(sent, ['Runtime.enable', 'Console.enable'])
  assert.throws(() => log.read(0), RangeError)
  assert.equal(log.read().entries.length, 0)
  events.append({ method: 'Network.loadingFinished' })
  events.append(event)
  const result = await log.wait(e => e.params.args[0].value === '1')
  assert.equal(result.value.params, params)
  assert.deepEqual(log.read().entries, [event])
  const next = log.wait(() => true, { after: result.cursor })
  controller.abort(new Error('app ended'))
  await assert.rejects(next, /app ended/)
})

test('direct CDP keeps Runtime.enable numbered without assuming a reply', async () => {
  const sent = []
  const inspector = new Inspector('org.velalab.exitprobe', async message => {
    sent.push(message)
    if (message.method === 'Runtime.enable') {
      inspector.receive({ method: 'Runtime.consoleAPICalled', params: { args: [{ value: 'press' }] } })
    }
    if (message.method === 'Console.enable') inspector.receive({ id: message.id, result: {} })
  }, async () => {}, {}, 'websocket')
  inspector.subscribed()
  inspector.started(inspector.target)
  const log = await observeConsole(inspector)
  assert.deepEqual(sent.map(({ method, id }) => [id, method]), [[1, 'Runtime.enable'], [2, 'Console.enable']])
  assert.equal(log.read().entries[0].params.args[0].value, 'press')
  await inspector.close()
})
