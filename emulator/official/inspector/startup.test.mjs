import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'
import { startupReader } from './startup.mjs'

const config = '{"mqttHost":"10.0.2.2","mqttPort":38005,"device":"vela_emulator_01234567"}'
const header = '[AIOTJS] [getMqttAddrFromFile:37] ide'
const interrupted = header + '[12/30 19:06:44] [41] [ap] [AfterSale] app_sale_init: '
const other = '[12/30 19:06:44] [41] [ap] [AfterSale] get_bat_health_cb: '
const tail = ' path ' + config
const started = '[AIOTJS] [start:47] ide connector start ...'

function replay(lines) {
  const log = new Events(32)
  const verify = startupReader({ log }, { timeout: 1000 })
  for (const line of lines) log.append(typeof line === 'string' ? { source: 'stdout', text: line } : line)
  log.append({ source: 'stdout', text: started })
  return verify(config)
}

test('match every possible insertion point after the Miwear ide marker against the expected address', async () => {
  await replay([header + tail + ' \r'])
  for (let i = 0; i < tail.length; i++) {
    const split = value => [header + value.slice(0, i) + other, other, other, value.slice(i) + ' ']
    await replay(split(tail))
    await assert.rejects(replay(split(tail.replace('01234567', '01234568'))), /未读取本次/)
  }
})

test('a log inside the device name still requires the exact prefix and the first following fragment', async () => {
  const split = tail.indexOf('lator_')
  const first = header + tail.slice(0, split) + other
  const last = tail.slice(split)
  await replay([first, other, other, last])
  for (const lines of [
    [first.replace('38005', '38006'), last], [first, last.replace('01234567', 'old')],
    [first, 'extra line', last], [first, last.slice(1), last], [first, started, last],
    [first, { source: 'stderr', text: last }], [first, last + 'more']
  ]) {
    await assert.rejects(replay(lines), /未读取本次/)
  }
})

test('require the expected config on the same stream before the connector starts', async () => {
  for (const lines of [
    [tail], [header + tail + 'more'], [header + ' path {} ' + header + tail],
    [interrupted, ' path {}', tail],
    [interrupted, started, tail], [interrupted, { source: 'stderr', text: tail }],
    [{ source: 'stderr', text: interrupted }, tail], [interrupted, interrupted, tail]
  ]) {
    await assert.rejects(replay(lines), /未读取本次/)
  }
})

test('a previously observed partial acknowledgement already closes the startup window', () => {
  for (const text of [interrupted, started]) {
    const log = new Events(4)
    log.append({ source: 'stdout', text })
    assert.throws(() => startupReader({ log }), /新会话/)
  }
})
