import assert from 'node:assert/strict'
import test from 'node:test'
import { Inspector } from '../inspector/protocol.mjs'

const target = 'org.velalab.pulsepad'
const app = name => ({ method: 'App.started', data: { packagename: name } })

function fixture() {
  const out = []
  const inspector = new Inspector(target, async message => out.push(message), async () => out.push('closed'))
  return { out, inspector }
}

test('both the subscribed debug channel and selected app are required', async () => {
  const { out, inspector } = fixture()
  inspector.receive(app('org.other.app'))
  inspector.subscribed()
  await assert.rejects(inspector.request('DOM.getDocument'), /连接/)
  const connected = inspector.attached()
  inspector.receive(app(target))
  assert.equal(await connected, target)
  await inspector.notify('HMR.setScriptSource', { packagename: target })
  assert.deepEqual(out, [{ method: 'HMR.setScriptSource', params: { packagename: target } }])
  await inspector.close()
  await inspector.close()
  assert.equal(out.length, 2)
  await assert.rejects(inspector.attached(), /关闭/)
})

test('CDP matches out-of-order replies by id and retains unsolicited events', async () => {
  const { inspector, out } = fixture()
  inspector.receive(app(target))
  inspector.subscribed()
  const first = inspector.request('DOM.getDocument', { depth: -1 })
  const second = inspector.request('Network.enable')
  inspector.receive({ method: 'DOM.documentUpdated', params: {} })
  inspector.receive({ id: out[1].id, result: {} })
  inspector.receive({ id: out[0].id, result: { root: { nodeId: 1 } } })
  assert.deepEqual(await second, {})
  assert.equal((await first).root.nodeId, 1)
  assert.deepEqual(inspector.events.read().entries.map(e => e.method), ['App.started', 'DOM.documentUpdated'])
  await inspector.close()
})

test('a stale connection, timeout or protocol error does not cause an implicit retry', async () => {
  const { inspector, out } = fixture()
  inspector.subscribed()
  inspector.receive(app(target))
  const result = inspector.request('Console.enable')
  inspector.receive({ id: out[0].id, error: { code: -1, message: 'not available' } })
  await assert.rejects(result, /Console.enable.*not available/)
  await assert.rejects(inspector.request('Runtime.enable', {}, { timeout: 5 }), /未收到回复/)
  const pending = inspector.request('Runtime.enable')
  inspector.receive({ id: out[1].id, result: {} })
  inspector.detached(new Error('disconnected'))
  await assert.rejects(pending, /disconnected/)
  assert.equal(out.length, 3)
  assert.equal(inspector.ready, false)
  await inspector.close()
})

test('the late disconnect of a destroyed Activity cannot cancel the next explicit launch', async () => {
  const { inspector } = fixture()
  inspector.subscribed()
  inspector.receive(app(target))
  const previous = inspector.lifetime
  inspector.detached(new Error('destroyed'), false)
  assert.equal(previous.aborted, true)
  const next = inspector.attached()
  inspector.detached(new Error('previous socket closed'))
  inspector.subscribed()
  inspector.receive(app(target))
  assert.equal(await next, target)
  assert.equal(inspector.lifetime.aborted, false)
  await inspector.close()
})

test('a broker failure before attachment is retained until a new subscription arrives', async () => {
  const { inspector } = fixture()
  inspector.subscribed()
  inspector.detached(new Error('keep alive timeout'))
  inspector.detached(new Error('socket closed'))
  await assert.rejects(inspector.attached({ timeout: 10 }), /keep alive timeout/)
  inspector.subscribed()
  const next = inspector.attached()
  inspector.receive(app(target))
  assert.equal(await next, target)
  await inspector.close()
  await assert.rejects(inspector.attached(), /已关闭/)
})

test('Miwear App.closed retires only the selected package on a shared MQTT connection', async () => {
  const { inspector, out } = fixture()
  inspector.subscribed()
  inspector.receive(app(target))
  const previous = inspector.lifetime
  const first = inspector.request('Runtime.getHeapUsage')
  inspector.receive({ method: 'App.closed' })
  for (const method of ['App.closed', 'App.stopped']) {
    inspector.receive({ method, data: { packagename: target + '2' } })
  }
  assert(inspector.ready)
  inspector.receive({ method: 'App.closed', data: { packagename: target } })
  assert(previous.aborted)
  assert(!inspector.ready)
  await assert.rejects(first, /已退出/)
  const waiting = inspector.attached()
  inspector.receive(app(target))
  assert.equal(await waiting, target)
  const second = inspector.request('Runtime.getHeapUsage')
  inspector.receive({ id: out[0].id, result: { usedSize: 99 } })
  inspector.receive({ id: out[1].id, result: { usedSize: 11 } })
  assert.equal((await second).usedSize, 11)
  inspector.receive({ method: 'App.stopped' })
  assert(!inspector.ready)
  await inspector.close()
})
