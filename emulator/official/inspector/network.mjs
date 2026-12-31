import { waitForAppEvent } from './protocol.mjs'

const final = new Set(['Network.loadingFinished', 'Network.loadingFailed'])
const observed = new Set(['Network.requestWillBeSent', 'Network.responseReceived', 'Network.dataReceived', ...final])

// Keep separate records for redirects and reused ids. A successful response
// alone does not prove the transfer finished; also observe loadingFinished.
function summarize(entries) {
  const transfers = []
  const latest = new Map()
  for (const { method, params } of entries) {
    if (!observed.has(method) || params?.requestId == null) continue
    const id = params.requestId
    let record = latest.get(id)
    // Observation can begin mid-transfer. Its response or failure must
    // remain separate even if we never saw the original request.
    if (record && method === 'Network.requestWillBeSent') {
      if (record.state === 'pending' && params.redirectResponse) {
        record.response = params.redirectResponse
        record.state = 'redirected'
      }
      record = undefined
    }
    if (!record) {
      record = { id, state: 'pending', received: 0 }
      latest.set(id, record)
      transfers.push(record)
    }
    switch (method) {
      case 'Network.requestWillBeSent':
        record.request = params.request
        record.started = params.timestamp
        break
      case 'Network.responseReceived':
        record.response = params.response
        break
      case 'Network.dataReceived':
        record.received += params.dataLength
        break
      case 'Network.loadingFinished':
        record.state = 'finished'
        record.encoded = params.encodedDataLength
        record.ended = params.timestamp
        break
      case 'Network.loadingFailed':
        record.state = 'failed'
        record.error = params.errorText
        record.ended = params.timestamp
        break
    }
  }
  return transfers
}

/**
 * 从启用时观察同一应用的请求，按 requestId 关联。原始通知保留在 inspector.events。
 * const network = await observeNetwork(inspector)
 * const { transfer, cursor } = await network.finished()
 * const next = await network.finished({ after: cursor })
 * 请求与响应头可能包含业务数据，交付报告只需引用方法、状态和长度等必要信息。
 */
export async function observeNetwork(inspector, options) {
  const { lifetime, events } = inspector
  const start = events.cursor
  await inspector.request('Network.enable', {}, options)
  function read() {
    lifetime.throwIfAborted()
    const { entries, cursor, missed } = events.read(start)
    return { transfers: summarize(entries), cursor, missed }
  }
  return {
    read,
    async finished({ id, after = start, timeout, signal } = {}) {
      if (after < start) throw new RangeError('游标早于网络观察的开始时间')
      const result = await waitForAppEvent(events, lifetime, event => final.has(event.method) &&
        event.params?.requestId != null &&
        (id === undefined || event.params.requestId === id), { after, timeout, signal })
      const { entries, missed } = events.read(start)
      if (missed) throw new Error('网络事件历史不完整')
      const timeline = entries.slice(0, result.cursor - start)
      const transfer = summarize(timeline).findLast(item => item.id === result.value.params.requestId)
      return { transfer, cursor: result.cursor }
    }
  }
}
