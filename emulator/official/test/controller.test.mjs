import assert from 'node:assert/strict'
import { Readable } from 'node:stream'
import test from 'node:test'
import { Controller } from '../controller.mjs'

function fakeSession() {
  const exit = Promise.withResolvers()
  const connection = { authMate: {}, client: {}, close() { this.closed = true } }
  const controller = new Controller({ completed: exit.promise, controller: () => connection })
  return { connection, controller, exit: exit.resolve }
}

test('state readback is independent of the requested VM transition', async () => {
  const { connection, controller, exit } = fakeSession()
  const sent = []
  connection.client.setVmState = (args, metadata, options, done) => {
    sent.push({ args, metadata, deadline: options.deadline })
    done(null, {})
  }
  connection.client.getVmState = (args, metadata, options, done) => done(null, { state: 'RUNNING' })
  await assert.rejects(controller.setPaused('yes'), TypeError)
  assert.deepEqual(await controller.setPaused(true), { requested: 'PAUSED', observed: 'RUNNING' })
  assert.equal(sent.length, 1)
  assert.deepEqual(sent[0].args, { state: 'PAUSED' })
  assert.equal(sent[0].metadata, connection.authMate)
  assert.ok(sent[0].deadline > Date.now())
  exit()
  await Promise.resolve()
  assert.equal(connection.closed, true)
  await assert.rejects(controller.state(), /已关闭/)
})

test('the SDK screen is read back from hardware fields and gRPC failures are surfaced', async () => {
  const { connection, controller } = fakeSession()
  const entry = Object.entries({
    'hw.lcd.width': '212', 'hw.lcd.height': '520', 'hw.lcd.density': '320',
    'hw.lcd.shape': 'pill-shaped', 'hw.device.flavor': 'band'
  }).map(([key, value]) => ({ key, value }))
  connection.client.getStatus = (args, metadata, options, done) => done(null,
    { hardwareConfig: { entry }, version: 'sdk', booted: false })
  assert.deepEqual(await controller.status(), {
    version: 'sdk', booted: false, screen: { width: 212, height: 520, density: 320, shape: 'pill-shaped', flavor: 'band' }
  })
  connection.client.getStatus = (args, metadata, options, done) => done(new Error('offline'))
  await assert.rejects(controller.status(), /offline/)
  controller.close()
})

test('ending consumption or aborting a blocked stream cancels the SDK call', async () => {
  const { connection, controller } = fakeSession()
  let cancelled = false
  const stream = Readable.from([1, 2])
  stream.cancel = () => { cancelled = true }
  connection.client.observe = () => stream
  for await (const frame of controller.stream('observe', {})) {
    assert.equal(frame, 1)
    break
  }
  assert.equal(cancelled, true)
  const blocked = new Readable({ read() {} })
  blocked.cancel = () => blocked.destroy(new Error('cancelled'))
  connection.client.observe = () => blocked
  const cancel = new AbortController()
  const pending = controller.stream('observe', {}, { signal: cancel.signal }).next()
  cancel.abort()
  await assert.rejects(pending, { name: 'AbortError' })
  controller.close()
})
