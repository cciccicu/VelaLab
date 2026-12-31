import assert from 'node:assert/strict'
import test from 'node:test'
import { Events } from '../events.mjs'
import { inlineMap, observeSources, original, readPageSource } from '../inspector/sources.mjs'

const url = 'webpack://app/src/page.ux'
const data = { version: 3, sources: [url], names: [], mappings: ';AAEE;' }
const mapUrl = 'data:application/json;charset=utf-8;base64,' + Buffer.from(JSON.stringify(data)).toString('base64')

test('map bundled JS without borrowing locations from earlier lines or reading external URLs', () => {
  assert.equal(inlineMap('file:///not-a-map'), null)
  assert.equal(inlineMap('https://example.org/map'), null)
  const map = inlineMap(mapUrl)
  assert.deepEqual(original(map, { lineNumber: 1, columnNumber: 0 }),
    { url, lineNumber: 2, columnNumber: 2, name: undefined })
  assert.equal(original(map, { lineNumber: 2 }), null)
  assert.throws(() => original(map, { lineNumber: -1 }), RangeError)
})

test('only read sources identified by the current debugger, including a map in source text', async () => {
  const events = new Events(8)
  const lifetime = new AbortController()
  const scripts = await observeSources({
    events, lifetime: lifetime.signal,
    async request(method, params) {
      if (method === 'Debugger.enable') {
        events.append({ method: 'Debugger.scriptParsed', params: { scriptId: '3', url: 'file://page.js' } })
      } else {
        assert.equal(method, 'Debugger.getScriptSource')
        assert.deepEqual(params, { scriptId: '3' })
        return { scriptSource: 'first\nsecond\n//# sourceMappingURL=' + mapUrl }
      }
    }
  })
  await assert.rejects(scripts.source('2'), /脚本/)
  assert.equal((await scripts.source('3')).original({ lineNumber: 1 }).url, url)
  lifetime.abort()
  await assert.rejects(scripts.source('3'), { name: 'AbortError' })
})

test('4.0 WebSocket reports scripts before Debugger.enable and must not reuse a partial list', async () => {
  const events = new Events(2)
  const inspector = {
    events, lifetime: new AbortController().signal, transport: 'websocket',
    async request(method) { assert.equal(method, 'Debugger.enable') }
  }
  const script = { scriptId: '1', url: 'file:///data/quickapp/app/org.velalab.exitprobe/app.js' }
  events.append({ method: 'Debugger.scriptParsed', params: script })
  events.append({ method: 'Runtime.executionContextCreated' })
  const direct = await observeSources(inspector)
  assert.deepEqual(direct.scripts(), [script])
  const mqtt = await observeSources({ ...inspector, transport: 'mqtt' })
  assert.deepEqual(mqtt.scripts(), [])
  events.append({ method: 'Runtime.consoleAPICalled' })
  assert.throws(direct.scripts, /不完整/)
})

test('require an exact byte match for uniquely reported page scripts including 20261106 labels', async () => {
  const url = 'file://pages/index/index.js'
  const loaded = Buffer.from('let text = "快应用"')
  const alias = { scriptId: '2', url: 'file://app.js' }
  let reports = [alias]
  let calls = 0
  const sources = {
    scripts: () => reports,
    source(id) {
      calls++
      return { script: reports.find(s => s.scriptId === id), scriptSource: loaded.toString() }
    }
  }
  assert.equal((await readPageSource(sources, url, loaded)).script, alias)
  await assert.rejects(readPageSource(sources, url, Buffer.from('other')), /不一致/)
  await assert.rejects(readPageSource(sources, 'file:///data/app/test/app.js', loaded), /唯一/)
  reports = [alias, { ...alias, scriptId: '1' }]
  await assert.rejects(readPageSource(sources, url, loaded), /唯一/)
  reports = [alias, { url, scriptId: '3' }]
  assert.equal((await readPageSource(sources, url, loaded)).script.scriptId, '3')
  reports = [{ url, scriptId: '3' }, { url, scriptId: '4' }]
  await assert.rejects(readPageSource(sources, url, loaded), /唯一/)
  assert.equal(calls, 3)
})
