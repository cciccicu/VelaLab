import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'
import { heapMeasurements } from '../verify/heap.mjs'

const enable = 'HeapProfiler.enable'
const usage = 'Runtime.getHeapUsage'
const collect = 'HeapProfiler.collectGarbage'
const capture = 'HeapProfiler.takeHeapSnapshot'
const chunk = JSON.stringify({
  snapshot: {
    node_count: 1, edge_count: 0,
    meta: {
      node_fields: ['name', 'self_size', 'edge_count', 'type'],
      node_types: ['string', 'number', 'number', ['synthetic']],
      edge_fields: ['to_node', 'type']
    }
  },
  strings: ['root'], nodes: [0, 0, 0, 0], edges: []
})

function fixture(onRequest) {
  const calls = []
  const events = new Events(16)
  const connection = new AbortController()
  let usedSize = 100
  return {
    calls, events, lifetime: connection.signal,
    async request(method, params, options) {
      calls.push(method)
      onRequest?.(method, connection)
      if (method === usage) return { usedSize: usedSize--, totalSize: 120 }
      if (method === capture) {
        assert.equal(options.timeout, 60000)
        assert.equal(params.captureNumericValue, true)
        events.append({ method: 'HeapProfiler.addHeapSnapshotChunk', params: { chunk } })
      }
      return {}
    }
  }
}

test('ordinary snapshots and usage-only checks do not request GC', async () => {
  const normal = fixture()
  const measure = await heapMeasurements(normal, {})
  const { sample } = await measure()
  assert.deepEqual(sample, { usedSize: 100, totalSize: 120, nodeCount: 1, edgeCount: 0, selfBytes: 0 })
  assert.deepEqual(normal.calls, [enable, usage, capture])
  const minimal = fixture()
  const read = await heapMeasurements(minimal, { snapshots: false })
  assert.deepEqual(await read(), { sample: { usedSize: 100, totalSize: 120 } })
  assert.deepEqual(minimal.calls, [enable, usage])
})

test('opt-in requests GC once per page, records both usage samples, and requires the full snapshot', async () => {
  const inspector = fixture()
  const measure = await heapMeasurements(inspector, { collectBeforeSnapshot: true })
  for (const usedSize of [100, 98]) {
    const { sample, snapshot } = await measure()
    assert.deepEqual(sample.beforeCollection, { usedSize, totalSize: 120 })
    assert.equal(sample.usedSize, usedSize - 1)
    assert.equal(snapshot.nodeCount, 1)
  }
  assert.deepEqual(inspector.calls, [enable, usage, collect, usage, capture, usage, collect, usage, capture])
})

test('a failed GC or an application exit prevents later requests without a fallback snapshot', async () => {
  const failure = new Error('unavailable')
  for (const method of [usage, collect]) {
    const inspector = fixture((name, connection) => {
      if (name !== method) return
      if (name === usage) connection.abort(failure)
      else throw failure
    })
    const measure = await heapMeasurements(inspector, { collectBeforeSnapshot: true })
    await assert.rejects(measure(), error => error === failure)
    assert.deepEqual(inspector.calls, method === usage ? [enable, usage] : [enable, usage, collect])
  }
})
