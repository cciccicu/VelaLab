import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'

test('an event can arrive before the command returns, but stale evidence never counts', async () => {
  const events = new Events(3)
  events.append('resumed')
  const before = events.cursor
  events.append('created')
  events.append('resumed')
  events.append('paused')
  assert.deepEqual(events.read(), { cursor: 4, missed: 1, entries: ['created', 'resumed', 'paused'] })
  await assert.rejects(events.wait(() => true, { after: 0 }), /丢失/)
  const first = await events.wait(value => value === 'resumed', { after: before })
  assert.deepEqual(first, { cursor: 3, value: 'resumed' })
  assert.deepEqual(events.read(first.cursor).entries, ['paused'])
  assert.throws(() => events.read(5))
})

test('a live log can be followed by several independent consumers and read after exit', async () => {
  const events = new Events(2)
  const a = events.wait(value => value === 'a')
  const b = events.wait(value => value === 'b')
  const c = events.wait(value => value === 'c')
  events.append('a')
  events.append('b')
  events.end(new Error('stopped'))
  events.append('c')
  await assert.rejects(c, /stopped/)
  assert.equal((await a).cursor, 1)
  assert.equal((await b).cursor, 2)
  await assert.rejects(events.wait(() => true), /stopped/)
  assert.equal((await events.wait(() => true, { after: 1 })).value, 'b')
})

test('timeout, cancellation and a failing predicate do not affect other waits', async () => {
  const events = new Events(2)
  await assert.rejects(events.wait(() => true, { timeout: 5 }), /超时/)
  const cancel = new AbortController()
  const one = events.wait(() => false, { signal: cancel.signal })
  const two = events.wait(() => { throw new Error('bad predicate') })
  const last = events.wait(() => true)
  cancel.abort()
  events.append('frame')
  await assert.rejects(one, { name: 'AbortError' })
  await assert.rejects(two, /bad predicate/)
  await assert.rejects(events.wait(() => true, { signal: cancel.signal }), { name: 'AbortError' })
  assert.equal((await last).value, 'frame')
})
