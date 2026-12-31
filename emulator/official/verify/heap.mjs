import { observeHeap } from '../inspector/heap.mjs'

// Validate before starting the compiler or preparing the device. A GC
// request changes the workload and must never be inferred from a timeout.
export function heapWorkload({ snapshots = true, collectBeforeSnapshot = false }) {
  if (typeof snapshots !== 'boolean') throw new TypeError('请明确选择是否抓取堆快照')
  if (typeof collectBeforeSnapshot !== 'boolean') throw new TypeError('快照前垃圾回收选项必须为布尔值')
  if (collectBeforeSnapshot && !snapshots) throw new TypeError('只读堆用量时不能请求快照前垃圾回收')
  return { snapshots, collectBeforeSnapshot }
}

export async function heapMeasurements(inspector, settings) {
  const { snapshots, collectBeforeSnapshot } = heapWorkload(settings)
  const { lifetime } = inspector
  const heap = await observeHeap(inspector)
  return async () => {
    const usage = await heap.usage()
    if (!snapshots) return { sample: usage }
    let current = usage
    if (collectBeforeSnapshot) {
      lifetime.throwIfAborted()
      await inspector.request('HeapProfiler.collectGarbage')
      current = { ...await heap.usage(), beforeCollection: usage }
    }
    const snapshot = await heap.snapshot()
    const { nodeCount, edgeCount, selfBytes } = snapshot
    return { sample: { ...current, nodeCount, edgeCount, selfBytes }, snapshot }
  }
}
