import assert from 'node:assert/strict'
import test from 'node:test'
import { verifyInspector, withInspectorProbe } from '../verify/inspector.mjs'

test('prebuilt checks validate the selected device and workload before opening the project', () => {
  const selected = { id: 'test', image: { id: 'vela-watch-5.0' }, screen: { width: 336, height: 480 } }
  assert.throws(() => withInspectorProbe({}, selected, assert.fail, { snapshots: 'false' }), /快照/)
  assert.throws(() => withInspectorProbe({}, selected, assert.fail, { collectBeforeSnapshot: 'false' }), /布尔值/)
  assert.throws(() => withInspectorProbe({}, selected, assert.fail, {
    snapshots: false, collectBeforeSnapshot: true
  }), /只读堆用量/)
  assert.throws(() => withInspectorProbe({}, { ...selected, id: null }, assert.fail), /已创建/)
  assert.throws(() => withInspectorProbe({}, { ...selected, screen: {} }, assert.fail), /测试坐标/)
  selected.image.id = 'vela-pre-4.0'
  assert.throws(() => withInspectorProbe({}, selected, assert.fail), /preFile/)
})

test('check launch mode and a durable PRE cleanup path before starting the test compiler', async () => {
  const session = {
    device: { image: { id: 'vela-pre-4.0' }, screen: { width: 336, height: 480 } },
    status: () => ({})
  }
  const apps = { session, info: assert.fail }
  await assert.rejects(verifyInspector(apps), /调试端口/)
  session.status = () => ({ legacyPort: '47332' })
  await assert.rejects(verifyInspector(apps), /preFile/)
  await assert.rejects(verifyInspector(apps, { snapshots: null }), /堆快照/)
  apps.info = async target => ({ target })
  await assert.rejects(verifyInspector(apps, { preFile: 'probe.rpk' }), /已安装/)
  session.device.image.id = 'vela-release-4.0'
  await assert.rejects(verifyInspector(apps), /已安装/)
  session.device.image.id = 'vela-watch-5.0'
  session.device.screen.width = 400
  await assert.rejects(verifyInspector(apps), /测试坐标/)
})

test('the HMR comparison requires explicit boolean options before opening the app', async () => {
  const { verifyHotUpdate } = await import('../verify/hot.mjs')
  const apps = { session: { device: { image: { id: 'vela-watch-5.0' }, screen: { width: 336, height: 480 } } } }
  await assert.rejects(verifyHotUpdate(apps, { remember: 'false' }), /布尔值/)
  await assert.rejects(verifyHotUpdate(apps, { reloadFirst: 'false' }), /布尔值/)
})

test('reject unsupported HMR screen coordinates and 4.0 sessions before compiling', async () => {
  const { verifyHotUpdate } = await import('../verify/hot.mjs')
  const device = { image: { id: 'vela-miwear-watch-5.0' }, screen: { width: 320, height: 320 } }
  const apps = { session: { device }, info: assert.fail }
  await assert.rejects(verifyHotUpdate(apps), /测试坐标/)
  device.image.id = 'vela-miwear-watch-5.0-beta'
  await assert.rejects(verifyHotUpdate(apps), /测试坐标/)
  device.image.id = 'vela-release-4.0'
  await assert.rejects(verifyHotUpdate(apps), /5.0/)
})
