import assert from 'node:assert/strict'
import test from 'node:test'
import { analyzeHeap } from '../inspector/heap.mjs'

function graph(strong, weak = []) {
  const nodes = [], edges = []
  strong.forEach((targets, index) => {
    const optional = weak[index] ?? []
    nodes.push(index === 0 ? 0 : 1, 0, index + 1, targets.length + optional.length)
    for (const to of targets) edges.push(0, 4 * to)
    for (const to of optional) edges.push(1, 4 * to)
  })
  return {
    snapshot: {
      node_count: strong.length, edge_count: edges.length / 2,
      meta: {
        node_fields: ['type', 'name', 'self_size', 'edge_count'],
        node_types: [['synthetic', 'object'], 'string', 'number', 'number'],
        edge_fields: ['type', 'to_node'], edge_types: [['property', 'weak'], 'node']
      }
    },
    nodes, edges, strings: ['test']
  }
}

test('a second strong path, a cycle and a weakly reachable parent have distinct effects', () => {
  const heap = analyzeHeap(graph([[1, 2], [3], [3], [1, 4], [], [4, 5]], [[5]]))
  const result = heap.retention()
  assert.equal(result.reachableCount, 5)
  assert.equal(result.ignoredWeakEdges, 1)
  assert.equal(result.unreachableBytes, 6)
  assert.deepEqual(result.nodes.map(node => node.retainedBytes), [15, 2, 3, 9, 5, null])
  assert.deepEqual(result.nodes.map(node => node.immediateDominator), [null, 0, 0, 0, 3, null])
  assert.equal(result.nodes[5].reachable, false)
  assert.equal(result.largest[0].index, 3)
  assert.equal(heap.largest[0].index, 5)
  assert.deepEqual(heap.pathTo(4).map(node => node.index), [0, 1, 3, 4])
  assert.equal(heap.pathTo(5), null)
})

// Independent check: remove one node at a time and measure the loss of
// reachability. Among strict dominators the closest loses the fewest nodes.
function verify(strong) {
  function walk(without) {
    const found = new Set(without === 0 ? [] : [0])
    for (const node of found) {
      for (const next of strong[node]) if (next !== without) found.add(next)
    }
    return found
  }
  const reachable = walk()
  const lost = strong.map((_, node) => reachable.difference(walk(node)))
  const { nodes } = analyzeHeap(graph(strong)).retention()
  for (const { index, immediateDominator, retainedBytes } of nodes) {
    const dominators = [...reachable].filter(n => n !== index && lost[n].has(index))
    const direct = dominators.sort((a, b) => lost[a].size - lost[b].size)[0]
    assert.equal(immediateDominator, direct ?? null)
    const size = [...lost[index]].reduce((total, n) => total + n + 1, 0)
    assert.equal(retainedBytes, reachable.has(index) ? size : null)
  }
}

test('check all directed three-node graphs and a cycle with two entries against removal', () => {
  for (let mask = 0; mask < 512; mask++) {
    verify([0, 1, 2].map(i => [0, 1, 2].filter(j => mask & (1 << (i * 3 + j)))))
  }
  verify([[1, 3], [2], [3, 4], [2, 5], [6], [6], [2, 7], []])
})

test('deep graphs are traversed without recursion and the synthetic root is excluded from ranking', () => {
  const n = 16000
  const chain = Array.from({ length: n }, (_, i) => i === n - 1 ? [] : [i + 1])
  const result = analyzeHeap(graph(chain)).retention()
  assert.equal(result.nodes[0].retainedBytes, n * (n + 1) / 2)
  assert.equal(result.nodes.at(-1).immediateDominator, n - 2)
  assert.equal(result.largest[0].index, 1)
})

test('do not guess the root, edge kind or a rounded byte count', () => {
  const unknown = graph([[1], []])
  unknown.edges[0] = 5
  assert.throws(() => analyzeHeap(unknown).retention(), /边类型/)
  const ambiguous = graph([[]])
  ambiguous.nodes[0] = 1
  assert.throws(() => analyzeHeap(ambiguous).retention(), /合成根/)
  const invalid = graph([[1], []])
  invalid.nodes[2] = Number.MAX_SAFE_INTEGER
  assert.throws(() => analyzeHeap(invalid).retention(), /整数/)
})
