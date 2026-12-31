// A heap can have a very deep object chain. Traverse iteratively and
// build predecessors only for nodes reachable through strong references.
function strongGraph(count, references) {
  const incoming = Array.from({ length: count }, () => [])
  const visited = new Uint8Array(count)
  const stack = [{ node: 0, edges: references(0) }]
  const order = []
  let ignoredWeakEdges = 0
  visited[0] = 1
  while (stack.length) {
    const { node, edges } = stack.at(-1)
    const { done, value } = edges.next()
    if (done) {
      order.push(node)
      stack.pop()
      continue
    }
    const { type, to } = value
    if (type === 'weak') {
      ignoredWeakEdges++
      continue
    }
    incoming[to].push(node)
    if (visited[to]) continue
    visited[to] = 1
    stack.push({ node: to, edges: references(to) })
  }
  return { incoming, order: order.reverse(), ignoredWeakEdges }
}

// Cooper, Harvey & Kennedy, "A Simple, Fast Dominance Algorithm".
// Every non-root node has at least one earlier predecessor in reverse
// postorder. Repeat to account for cycles and cross edges.
function dominators(incoming, order) {
  const rank = new Uint32Array(incoming.length)
  order.forEach((node, i) => { rank[node] = i })
  const parent = new Int32Array(incoming.length).fill(-1)
  parent[0] = 0
  function common(a, b) {
    while (a !== b) {
      if (rank[a] > rank[b]) a = parent[a]
      else b = parent[b]
    }
    return a
  }
  let changed
  do {
    changed = false
    for (let i = 1; i < order.length; i++) {
      const node = order[i]
      let candidate = -1
      for (const source of incoming[node]) {
        if (parent[source] === -1) continue
        candidate = candidate === -1 ? source : common(candidate, source)
        if (candidate === 0) break
      }
      if (parent[node] === candidate) continue
      parent[node] = candidate
      changed = true
    }
  } while (changed)
  return parent
}

export function retention(nodes, references) {
  if (nodes[0]?.type !== 'synthetic') throw new Error('快照没有可识别的合成根')
  const { order, incoming, ignoredWeakEdges } = strongGraph(nodes.length, references)
  const parent = dominators(incoming, order)
  const retained = nodes.map(node => node.selfBytes)
  // A dominator always precedes its descendants in reverse postorder.
  for (let i = order.length - 1; i > 0; i--) {
    const node = order[i]
    retained[parent[node]] += retained[node]
  }
  let unreachableBytes = 0
  const result = nodes.map((node, index) => {
    const reachable = parent[index] !== -1
    if (!reachable) unreachableBytes += node.selfBytes
    return {
      ...node, reachable,
      immediateDominator: reachable && index !== 0 ? parent[index] : null,
      retainedBytes: reachable ? retained[index] : null
    }
  })
  if (!Number.isSafeInteger(retained[0] + unreachableBytes)) throw new Error('堆快照大小超出安全整数范围')
  const largest = result.filter(node => node.reachable && node.index !== 0)
    .sort((a, b) => b.retainedBytes - a.retainedBytes).slice(0, 20)
  return { nodes: result, largest, reachableCount: order.length, unreachableBytes, ignoredWeakEdges }
}
