import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'
import { analyzeHeap, compareHeaps, observeHeap } from '../inspector/heap.mjs'

function example() {
  return {
    snapshot: {
      node_count: 4, edge_count: 4,
      meta: {
        node_fields: ['name', 'self_size', 'edge_count', 'type'],
        node_types: ['string', 'number', 'number', ['synthetic', 'object']],
        edge_fields: ['to_node', 'type'],
        edge_types: ['node', ['property', 'weak']]
      }
    },
    strings: ['root', 'A', 'B', 'C'],
    nodes: [0, 0, 2, 0, 1, 20, 1, 1, 2, 30, 1, 1, 3, 40, 0, 1],
    edges: [4, 0, 12, 1, 8, 0, 4, 0]
  }
}

test('heap summary follows metadata, handles cycles and excludes weak retaining paths', () => {
  const snapshot = analyzeHeap(example())
  assert.equal(snapshot.selfBytes, 90)
  assert.equal(snapshot.groups[0].name, 'C')
  assert.deepEqual(snapshot.pathTo(2).map(n => n.name), ['root', 'A', 'B'])
  assert.equal(snapshot.pathTo(3), null)
  assert.throws(() => snapshot.pathTo(4), RangeError)
  const next = example()
  next.nodes[5] += 60
  next.nodes[9] -= 15
  assert.deepEqual(compareHeaps(snapshot, analyzeHeap(next)).map(c => c.bytesDelta), [60, -15])
})

test('reject truncated snapshots and inconsistent node and edge offsets', () => {
  const malformed = example()
  malformed.edges[0] = 3
  assert.throws(() => analyzeHeap(malformed), /不存在的节点/)
  malformed.nodes[2] = 3
  assert.throws(() => analyzeHeap(malformed), /边数/)
  malformed.nodes.pop()
  assert.throws(() => analyzeHeap(malformed), /不完整/)
})

test('snapshot progress can report completion before any payload and a second request cannot interleave', async () => {
  const events = new Events(10)
  const heap = await observeHeap({
    lifetime: new AbortController().signal,
    events,
    async request(method) {
      if (method === 'HeapProfiler.enable') return {}
      assert.equal(method, 'HeapProfiler.takeHeapSnapshot')
      events.append({ method: 'HeapProfiler.reportHeapSnapshotProgress', params: { finished: 1 } })
      const source = JSON.stringify(example())
      for (const chunk of [source.slice(0, 42), source.slice(42)]) {
        events.append({ method: 'HeapProfiler.addHeapSnapshotChunk', params: { chunk } })
      }
      return {}
    }
  })
  const first = heap.snapshot()
  await assert.rejects(heap.snapshot(), /并发/)
  assert.equal((await first).nodeCount, 4)
})

async function transfer(deliver, capacity = 8) {
  const events = new Events(capacity)
  const connection = new AbortController()
  const heap = await observeHeap({
    lifetime: connection.signal, events,
    async request(method) {
      if (method === 'HeapProfiler.enable') return {}
      const chunk = value => events.append({ method: 'HeapProfiler.addHeapSnapshotChunk', params: { chunk: value } })
      return deliver(chunk, connection)
    }
  })
  return heap.snapshot()
}

test('missing or malformed fragments cannot be silently coerced into a valid heap', async () => {
  const source = JSON.stringify(example())
  for (const invalid of [undefined, null, []]) {
    await assert.rejects(transfer(chunk => {
      chunk(source.slice(0, 42))
      chunk(invalid)
      chunk(source.slice(42))
    }), /分片格式/)
  }
  await assert.rejects(transfer(() => {}), /完整的堆快照分片/)
  await assert.rejects(transfer(chunk => {
    chunk('lost')
    chunk(source)
  }, 1), /完整的堆快照分片/)
})

test('even a parseable payload needs a successful reply in the same application lifetime', async () => {
  const failure = new Error('keep alive timeout')
  await assert.rejects(transfer(chunk => {
    chunk(JSON.stringify(example()))
    throw failure
  }), error => error === failure)
  await assert.rejects(transfer((chunk, connection) => {
    chunk(JSON.stringify(example()))
    connection.abort(failure)
  }), error => error === failure)
})
