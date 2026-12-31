import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'
import { observeNetwork } from '../inspector/network.mjs'

async function observe(capacity = 20) {
  const events = new Events(capacity)
  const client = { events, lifetime: new AbortController().signal, request: async method => assert.equal(method, 'Network.enable') }
  return {
    add: (event, requestId, params) => events.append({ method: 'Network.' + event, params: { requestId, ...params } }),
    network: await observeNetwork(client)
  }
}

test('interleaved requests, redirects and failed transfers retain their own state', async () => {
  const { add, network } = await observe()
  add('requestWillBeSent', '1', { request: { url: '/a' } })
  add('requestWillBeSent', '2', { request: { url: '/b' } })
  add('requestWillBeSent', '1', { request: { url: '/c' }, redirectResponse: { status: 302 } })
  add('responseReceived', '1', { response: { status: 200 } })
  add('dataReceived', '1', { dataLength: 16 })
  add('loadingFailed', '2', { errorText: 'offline' })
  assert.equal(network.read().transfers.at(-1).state, 'pending')
  add('loadingFinished', '1', { encodedDataLength: 16 })
  const { transfer } = await network.finished({ id: '1' })
  assert.equal(transfer.request.url, '/c')
  assert.equal(transfer.response.status, 200)
  assert.equal(transfer.received, 16)
  assert.equal(transfer.state, 'finished')
  assert.equal((await network.finished()).transfer.error, 'offline')
  assert.equal(network.read().transfers[0].state, 'redirected')
})

test('a lost request history is surfaced to the observer', async () => {
  const { add, network } = await observe(1)
  add('requestWillBeSent', '1', { request: { url: '/a' } })
  add('loadingFinished', '1', { encodedDataLength: 16 })
  assert.equal(network.read().missed, 1)
  await assert.rejects(network.finished(), /丢失/)
})

test('an in-flight response at attachment cannot supply a later request with the same id', async () => {
  const { add, network } = await observe()
  add('responseReceived', '7', { response: { status: 404 } })
  add('dataReceived', '7', { dataLength: 23 })
  add('loadingFailed', '7', { errorText: 'cancelled' })
  add('requestWillBeSent', '7', { request: { url: '/next' } })
  add('loadingFinished', '7', { encodedDataLength: 0 })

  const first = await network.finished()
  assert.equal(first.transfer.error, 'cancelled')
  assert.equal(first.transfer.request, undefined)
  const next = await network.finished({ after: first.cursor })
  assert.equal(next.transfer.request.url, '/next')
  assert.equal(next.transfer.received, 0)
  assert.equal(next.transfer.error, undefined)
  assert.equal(next.transfer.response, undefined)
  assert.deepEqual(network.read().transfers, [first.transfer, next.transfer])
})

test('only transfer events with an id participate in the timeline', async () => {
  const { add, network } = await observe()
  add('requestWillBeSentExtraInfo', 'a', { headers: {} })
  add('loadingFinished', null, {})
  add('requestWillBeSent', 0, { request: { url: '/empty' } })
  add('loadingFinished', 0, { encodedDataLength: 0 })
  const { transfer } = await network.finished()
  assert.equal(transfer.id, 0)
  assert.deepEqual(network.read().transfers, [transfer])
})

test('redirect metadata cannot rewrite a completed transfer', async () => {
  const { add, network } = await observe()
  add('requestWillBeSent', '3', { request: { url: '/old' } })
  add('responseReceived', '3', { response: { status: 204 } })
  add('loadingFinished', '3', { encodedDataLength: 0 })
  const first = await network.finished()
  add('requestWillBeSent', '3', { request: { url: '/new' }, redirectResponse: { status: 302 } })
  const [old, next] = network.read().transfers
  assert.deepEqual(old, first.transfer)
  assert.equal(next.request.url, '/new')
  assert.equal(next.state, 'pending')
})
