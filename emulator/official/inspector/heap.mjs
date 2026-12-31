import { retention } from './retention.mjs'

const collecting = new WeakSet()
const key = group => JSON.stringify([group.type, group.name])

function required(fields, name) {
  const index = fields.indexOf(name)
  if (index === -1) throw new Error(`快照缺少字段 ${name}`)
  return index
}

function count(n) {
  if (!Number.isSafeInteger(n) || n < 0) throw new Error('堆快照中的计数或偏移无效')
  return n
}

// Vela emits the Chrome heap snapshot layout. Offsets into the flat nodes
// array are not object IDs. Preserve the original data for offline analysis.
export function analyzeHeap(raw) {
  const { snapshot, nodes, edges, strings } = raw
  const { meta, node_count: nodeCount, edge_count: edgeCount } = snapshot
  const nf = meta.node_fields
  const ef = meta.edge_fields
  if (nodes.length !== count(nodeCount) * nf.length || edges.length !== count(edgeCount) * ef.length) {
    throw new Error('堆快照记录不完整')
  }
  const type = required(nf, 'type')
  const name = required(nf, 'name')
  const size = required(nf, 'self_size')
  const outgoing = required(nf, 'edge_count')
  const to = required(ef, 'to_node')
  const edge = required(ef, 'type')
  const objects = []
  const groups = new Map()
  let offset = 0
  let selfBytes = 0
  for (let i = 0; i < nodes.length; i += nf.length) {
    const node = {
      index: objects.length, type: meta.node_types[type][nodes[i + type]],
      name: strings[nodes[i + name]], selfBytes: count(nodes[i + size])
    }
    if (node.type == null || node.name == null) throw new Error('快照中的类型或名称索引无效')
    const end = offset + count(nodes[i + outgoing]) * ef.length
    objects.push({ node, offset, end })
    offset = end
    selfBytes += node.selfBytes
    const id = key(node)
    if (!groups.has(id)) groups.set(id, { type: node.type, name: node.name, count: 0, selfBytes: 0 })
    groups.get(id).count++
    groups.get(id).selfBytes += node.selfBytes
  }
  if (offset !== edges.length) throw new Error('快照中节点所引用的边数不符')
  for (let i = 0; i < edges.length; i += ef.length) {
    const position = count(edges[i + to])
    if (position >= nodes.length || position % nf.length) throw new Error('快照引用了不存在的节点')
  }

  function *references(index) {
    const { offset, end } = objects[index]
    const kinds = meta.edge_types?.[edge]
    if (!Array.isArray(kinds)) throw new Error('快照缺少边类型定义')
    for (let i = offset; i < end; i += ef.length) {
      const type = kinds[count(edges[i + edge])]
      if (typeof type !== 'string') throw new Error('快照引用了不存在的边类型')
      yield { type, to: edges[i + to] / nf.length }
    }
  }

  // A shortest strong path and the dominator chain can be different.
  function pathTo(index) {
    if (!objects[count(index)]) throw new RangeError('堆节点索引越界')
    if (objects[0].node.type !== 'synthetic') throw new Error('快照没有可识别的合成根')
    const parent = new Map([[0, null]])
    const queue = [0]
    for (const current of queue) {
      if (current === index) {
        const path = []
        for (let p = index; p !== null; p = parent.get(p)) path.push(objects[p].node)
        return path.reverse()
      }
      for (const { type, to: dest } of references(current)) {
        if (type === 'weak' || parent.has(dest)) continue
        parent.set(dest, current)
        queue.push(dest)
      }
    }
    return null
  }

  return {
    raw, nodeCount, edgeCount, selfBytes, pathTo,
    retention: () => retention(objects.map(item => item.node), references),
    groups: [...groups.values()].sort((a, b) => b.selfBytes - a.selfBytes),
    largest: objects.map(o => o.node).sort((a, b) => b.selfBytes - a.selfBytes).slice(0, 20)
  }
}

export function compareHeaps(before, after) {
  const changes = new Map()
  function add(groups, sign) {
    for (const group of groups) {
      const id = key(group)
      if (!changes.has(id)) changes.set(id, { type: group.type, name: group.name, countDelta: 0, bytesDelta: 0 })
      changes.get(id).countDelta += sign * group.count
      changes.get(id).bytesDelta += sign * group.selfBytes
    }
  }
  add(before.groups, -1)
  add(after.groups, 1)
  return [...changes.values()].filter(c => c.countDelta || c.bytesDelta)
    .sort((a, b) => b.bytesDelta - a.bytesDelta)
}

/**
 * const heap = await observeHeap(inspector)
 * const before = await heap.snapshot()
 * // 操作页面后抓取第二份快照
 * const after = await heap.snapshot()
 * const growth = compareHeaps(before, after)
 * const route = after.pathTo(after.largest[0].index)
 * usage() 给出运行时堆占用。快照汇总的是节点自身大小，仅凭两次差异不能断言泄漏。
 */
export async function observeHeap(inspector, options) {
  const { lifetime, events } = inspector
  await inspector.request('HeapProfiler.enable', {}, options)
  return {
    async usage(requestOptions) {
      lifetime.throwIfAborted()
      return inspector.request('Runtime.getHeapUsage', {}, requestOptions)
    },
    async snapshot({ signal, timeout = 60000 } = {}) {
      lifetime.throwIfAborted()
      if (collecting.has(inspector)) throw new Error('同一实例不能并发抓取堆快照')
      collecting.add(inspector)
      try {
        const after = events.cursor
        // reportHeapSnapshotProgress.finished can precede the first chunk.
        await inspector.request('HeapProfiler.takeHeapSnapshot', {
          reportProgress: true, treatGlobalObjectsAsRoots: true,
          captureNumericValue: true, exposeInternals: false
        }, { signal, timeout })
        lifetime.throwIfAborted()
        const { entries, missed } = events.read(after)
        const chunks = entries.filter(e => e.method === 'HeapProfiler.addHeapSnapshotChunk')
          .map(e => e.params?.chunk)
        if (missed || !chunks.length) throw new Error('未收到完整的堆快照分片')
        // join() would silently drop a missing chunk or coerce a non-string.
        if (chunks.some(chunk => typeof chunk !== 'string')) throw new Error('堆快照分片格式无效')
        return analyzeHeap(JSON.parse(chunks.join('')))
      } finally {
        collecting.delete(inspector)
      }
    }
  }
}
