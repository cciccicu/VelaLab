import assert from 'node:assert/strict'
import test from 'node:test'
import { Inspector } from '../inspector/protocol.mjs'
import { observeConsole } from '../inspector/console.mjs'
import { observeDebugger } from '../inspector/debugger.mjs'
import { observeNetwork } from '../inspector/network.mjs'

const target = 'org.velalab.pulsepad'
const output = { method: 'Runtime.consoleAPICalled', params: { args: [] } }
const finished = { method: 'Network.loadingFinished', params: { requestId: '1', encodedDataLength: 16 } }
const paused = { method: 'Debugger.paused', params: { callFrames: [] } }

async function fixture(t) {
  const sent = []
  const inspector = new Inspector(target, async request => {
    sent.push(request)
    if (request.method.endsWith('.enable')) inspector.receive({ id: request.id, result: {} })
  }, async () => {})
  t.after(() => inspector.close())
  const app = (method, packagename = target) => inspector.receive({ method, data: { packagename } })
  inspector.subscribed()
  app('App.started')
  const js = await observeConsole(inspector)
  const network = await observeNetwork(inspector)
  const debug = await observeDebugger(inspector)
  return { inspector, sent, app, js, network, debug }
}

test('one batch can resolve four transactions and restart the same package before delivery', async t => {
  const { inspector, sent, app, js, network, debug } = await fixture(t)
  const old = inspector.lifetime
  const pending = [
    inspector.request('Runtime.getHeapUsage'), js.wait(() => true), network.finished(), debug.paused()
  ]
  inspector.receive({ id: sent.at(-1).id, result: { usedSize: 42 } })
  for (const message of [output, finished, paused]) inspector.receive(message)
  app('App.closed')
  app('App.started')

  assert(old.aborted)
  assert(inspector.ready)
  await Promise.all(pending.map(result => assert.rejects(result, error => error === old.reason)))
  assert.equal(sent.filter(req => req.method === 'Runtime.getHeapUsage').length, 1)
  const next = inspector.request('Runtime.getHeapUsage')
  inspector.receive({ id: sent.at(-1).id, result: { usedSize: 100 } })
  assert.equal((await next).usedSize, 100)
  assert(inspector.events.read().entries.includes(output))
})

test('an early event in the same app remains valid across unrelated and duplicate lifecycle notices', async t => {
  const { inspector, app, js, network, debug } = await fixture(t)
  const after = inspector.events.cursor
  for (const message of [output, finished, paused]) inspector.receive(message)
  const pending = [js.wait(() => true), network.finished(), debug.paused({ after })]
  app('App.closed', target + '2')
  app('App.started')
  const [message, request, frame] = await Promise.all(pending)
  assert.equal(message.value, output)
  assert.equal(request.transfer.encoded, 16)
  assert.equal(frame.frames, paused.params.callFrames)
})

test('a later exit cannot replace an earlier protocol or observer error', async t => {
  const { inspector, sent, app, js } = await fixture(t)
  const failure = new Error('test predicate failed')
  const response = inspector.request('Runtime.getHeapUsage')
  const event = js.wait(() => { throw failure })
  inspector.receive({ id: sent.at(-1).id, error: { code: -1, message: 'not available' } })
  inspector.receive(output)
  app('App.closed')
  await assert.rejects(response, /Runtime.getHeapUsage -1: not available/)
  await assert.rejects(event, error => error === failure)
})

test('a launch wait cannot attach to a replacement of the app in the same batch', async t => {
  const inspector = new Inspector(target, async () => {}, async () => {})
  t.after(() => inspector.close())
  inspector.subscribed()
  const waiting = inspector.attached()
  inspector.started(target)
  const first = inspector.lifetime
  inspector.receive({ method: 'App.closed', data: { packagename: target } })
  inspector.started(target)
  await assert.rejects(waiting, error => error === first.reason)
  assert.equal(await inspector.attached(), target)
})

test('a one-way send that completes after app replacement is unconfirmed and never resent', async t => {
  const { inspector, sent, app } = await fixture(t)
  const first = inspector.lifetime
  const notification = inspector.notify('HMR.setScriptSource', { packagename: target })
  app('App.stopped')
  app('App.started')
  await assert.rejects(notification, error => error === first.reason)
  assert.equal(sent.filter(message => message.method === 'HMR.setScriptSource').length, 1)
})
