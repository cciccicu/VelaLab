import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'
import { readDeviceInfo } from '../verify/device.mjs'

test('preserve missing API level rather than inferring it from the OS or platform version', async () => {
  const session = { log: new Events(4) }
  session.log.append({ text: 'VelaLabSDKInfo {"width":1,"height":1,"apiLevel":3}' })
  const after = session.log.cursor
  session.log.append({ text: '[quickapp] VelaLabSDKInfo {"width":466,"height":466,"platform":1070}\x1b[0m' })
  assert.deepEqual(await readDeviceInfo(session, { after }), { width: 466, height: 466, platform: 1070 })
})

test('refuse failed metadata and partial console output', async () => {
  for (const body of ['{"error":1}', '{"apiLevel":3}', '{"width":']) {
    const session = { log: new Events(4) }
    session.log.append({ text: '[quickapp] VelaLabSDKInfo ' + body })
    await assert.rejects(readDeviceInfo(session, { after: 0 }))
  }
})
