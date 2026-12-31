import assert from 'node:assert/strict'
import test from 'node:test'
import { frames, screenshot } from '../display.mjs'

function raw(seq) {
  return {
    format: { format: 'RGB888', width: 3, height: 4 }, image: Buffer.alloc(36), seq,
    timestampUs: '1798633568087451'
  }
}

test('screen streaming preserves device time, scaling, missing and empty frames', async () => {
  const results = []
  const controller = {
    async *stream(name, args) {
      assert.equal(name, 'streamScreenshot')
      assert.deepEqual(args, { width: 3, height: 4, format: 'RGB888' })
      yield raw(0)
      yield raw(1)
      yield { ...raw(6), image: Buffer.alloc(0) }
    }
  }
  for await (const frame of frames(controller, { width: 3, height: 4, format: 'RGB888' })) {
    results.push(frame)
  }
  assert.deepEqual(results.map(f => f.dropped), [0, 0, 4])
  assert.equal(results[1].timestampUs, '1798633568087451')
  assert.equal(results[2].empty, true)
})

test('screenshot verifies the returned pixel dimensions before handing out bytes', async () => {
  const target = raw(0)
  const controller = { call: async () => target }
  await assert.rejects(screenshot(controller, { width: -1 }), RangeError)
  await assert.rejects(screenshot(controller, { format: 'jpeg' }), /格式/)
  assert.equal((await screenshot(controller, { format: 'RGB888' })).image, target.image)
  target.format.format = 'RGBA8888'
  await assert.rejects(screenshot(controller), /长度/)
  target.format.format = 'PNG'
  await assert.rejects(screenshot(controller), /PNG/)
  target.image = Buffer.from('89504e470d0a1a0a0000000d494844520000000300000004', 'hex')
  assert.equal((await screenshot(controller)).height, 4)
  target.format.width = 4
  await assert.rejects(screenshot(controller), /尺寸/)
})
