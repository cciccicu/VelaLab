import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'
import { input, miwearPointer } from '../input.mjs'
import { pulseLayout, withPulseInput } from '../verify/input.mjs'

const status = async () => ({ screen: { width: 336, height: 480 } })

test('validate both ends against native LCD coordinates before pressing', async () => {
  const sent = []
  const keys = await input({ status, call(method, args) { sent.push({ method, args }) } })
  const start = { x: 0, y: 0 }
  await assert.rejects(keys.swipe(start, { x: 336, y: 479 }), RangeError)
  await assert.rejects(keys.tap({ x: 300, y: -1 }), RangeError)
  await assert.rejects(keys.press('Power', { duration: -1 }), RangeError)
  assert.equal(sent.length, 0)
  await keys.swipe(start, { x: 10, y: 20 }, { duration: 0, steps: 2 })
  assert.deepEqual(sent.map(s => s.args), [
    { x: 0, y: 0, buttons: 1 }, { x: 5, y: 10, buttons: 1 },
    { x: 10, y: 20, buttons: 1 }, { x: 10, y: 20, buttons: 0 }
  ])
  assert.ok(sent.every(s => s.method === 'sendMouse'))
})

test('a cancelled touch still releases and preserves the cancellation', async () => {
  const sent = []
  const cancel = new AbortController()
  const keys = await input({ status, call(method, args) { sent.push(args.buttons); cancel.abort() } })
  await assert.rejects(keys.tap({ x: 12, y: 34 }, { signal: cancel.signal }), { name: 'AbortError' })
  assert.deepEqual(sent, [1, 0])
})

test('named and Evdev input use independent key fields, SDK errors reach the caller', async () => {
  const sent = []
  const keys = await input({
    status,
    call(method, args) {
      assert.equal(method, 'sendKey')
      if (args.key === 'unknown') throw new Error('SDK rejected')
      sent.push(args)
    }
  })
  await keys.press('GoBack', { duration: 0 })
  await keys.press(116, { duration: 0 })
  assert.deepEqual(sent, [
    { key: 'GoBack', eventType: 'keydown' }, { key: 'GoBack', eventType: 'keyup' },
    { codeType: 'Evdev', keyCode: 116, eventType: 'keydown' },
    { codeType: 'Evdev', keyCode: 116, eventType: 'keyup' }
  ])
  await assert.rejects(keys.press('unknown'), /SDK/)
})

function miwearSession(notify) {
  const log = new Events(12)
  const calls = []
  const session = {
    log, calls, device: { image: { id: 'vela-miwear-watch-5.0' } },
    completed: new Promise(() => {}),
    controller: () => ({
      close() {},
      client: {
        getStatus(payload, metadata, options, done) {
          done(null, { hardwareConfig: { entry: [
            { key: 'hw.lcd.width', value: '466' }, { key: 'hw.lcd.height', value: '466' }
          ] } })
        },
        sendMouse(point, metadata, options, done) {
          calls.push({ ...point })
          notify(log, point.buttons, calls)
          done(null, {})
        }
      }
    })
  }
  return session
}

for (const id of ['vela-miwear-watch-5.0', 'vela-miwear-watch-5.0-beta']) {
  test(`${id} driver acknowledgement precedes release and reports both records`,
    t => checkAcknowledgement(t, id))
}

async function checkAcknowledgement(t, id) {
  const session = miwearSession((log, down, calls) => {
    setTimeout(() => {
      if (down) assert.equal(calls.length, 1)
      log.append({ text: '[12/30 15:27:03] [41] [ap] [touch] touchpad_read: ' + (down ? 'pressed' : 'released') })
    }, 10)
  })
  session.device.image.id = id
  const pointer = await miwearPointer(session)
  t.after(pointer.close)
  const point = { x: 93, y: 132 }
  const pressed = pointer.tap(point, { duration: 0 })
  point.x = 0
  await assert.rejects(pointer.tap(point), /尚未/)
  const receipt = await pressed
  assert.match(receipt.pressed, /pressed$/)
  assert.match(receipt.released, /released$/)
  assert.deepEqual(session.calls.map(({ x, buttons }) => [x, buttons]), [[93, 1], [93, 0]])
}

test('stale, absent or cancelled driver feedback never triggers a second press', async t => {
  const session = miwearSession(() => {})
  session.log.append({ text: '[ap] [touch] touchpad_read: pressed' })
  const pointer = await miwearPointer(session)
  t.after(pointer.close)
  const point = { x: 93, y: 132 }
  await assert.rejects(pointer.tap(point, { timeout: 15 }), /超时/)
  const abort = new AbortController()
  const pending = pointer.tap(point, { signal: abort.signal })
  abort.abort()
  await assert.rejects(pending, { name: 'AbortError' })
  assert.deepEqual(session.calls.map(p => p.buttons), [1, 0, 1, 0])
  session.device.image.id = 'vela-watch-5.0'
  await assert.rejects(miwearPointer(session), /触摸驱动/)
})

test('a release queued before our own release is not a matching acknowledgement', async t => {
  const session = miwearSession((log, down) => {
    if (!down) return
    log.append({ text: '[ap] [touch] touchpad_read: pressed' })
    log.append({ text: '[ap] [touch] touchpad_read: released' })
  })
  const pointer = await miwearPointer(session)
  t.after(pointer.close)
  await assert.rejects(pointer.tap({ x: 93, y: 132 }, { duration: 0, timeout: 15 }), /超时/)
  assert.deepEqual(session.calls.map(p => p.buttons), [1, 0])
})

test('PulsePad uses one set of native coordinates and releases its test channel on errors', async () => {
  assert.deepEqual(pulseLayout({ width: 336, height: 480 }).stats, { x: 225, y: 365 })
  assert.throws(() => pulseLayout({ width: 168, height: 240 }), /测试坐标/)
  const session = miwearSession((log, down) => {
    log.append({ text: '[ap] [touch] touchpad_read: ' + (down ? 'pressed' : 'released') })
  })
  session.device.screen = { width: 466, height: 466 }
  const { client } = session.controller()
  let closed = 0
  session.controller = () => ({ client, close() { closed++ } })
  await assert.rejects(withPulseInput(session, async touch => {
    await touch.one(0)
    throw new Error('callback failed')
  }), /callback failed/)
  assert.deepEqual(session.calls.map(({ x, y, buttons }) => [x, y, buttons]), [[93, 132, 1], [93, 132, 0]])
  assert.equal(closed, 1)
  session.device.image.id = 'vela-pre-4.0'
  client.getStatus = (payload, metadata, options, done) => done(new Error('no status'))
  await assert.rejects(withPulseInput(session, assert.fail), /no status/)
  assert.equal(closed, 2)
})
