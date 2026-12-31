import assert from 'node:assert/strict'
import test from 'node:test'
import { Inspector } from '../inspector/protocol.mjs'
import { withDebugInstall, withInstalledApp, withProbeCheck } from '../verify/install.mjs'

const target = 'org.velalab.pulsepad'

test('a prepared test cannot start after project cleanup or service overlapping callers', async () => {
  const stale = await withProbeCheck(start => start, assert.fail)
  await assert.rejects(stale(), /回调结束/)
  const blocked = Promise.withResolvers()
  const calls = []
  const job = withProbeCheck(async start => {
    const first = start(1)
    await assert.rejects(start(2), /执行一次/)
    blocked.resolve()
    return first
  }, async id => {
    calls.push(id)
    await blocked.promise
    return 'confirmed'
  })
  assert.equal(await job, 'confirmed')
  assert.deepEqual(calls, [1])
})

test('an early caller exit cannot remove the fixture during a check or mask a failure', async () => {
  const callback = new Error('callback')
  const device = new Error('device')
  const result = withProbeCheck(start => {
    start()
    throw callback
  }, async () => {
    await Promise.resolve()
    throw device
  })
  await assert.rejects(result, error =>
    error instanceof AggregateError && error.cause === callback && error.errors[1] === device)
})

function fixture() {
  const calls = []
  const inspector = new Inspector(target, async () => {}, async () => {})
  inspector.subscribed()
  const apps = {
    session: { log: { cursor: 7 } },
    async install() { calls.push('install'); return { target } },
    async start() {
      calls.push('start')
      inspector.receive({ method: 'App.started', data: { packagename: target } })
    },
    async stop() { calls.push('stop') },
    async uninstall() { calls.push('uninstall') }
  }
  const verify = run => withDebugInstall(apps, inspector, 'first.rpk', run, { timeout: 50 })
  return { apps, inspector, calls, verify }
}

test('do not start a debug launch when installation outlives the transport', async () => {
  const { apps, inspector, calls, verify } = fixture()
  apps.install = async () => {
    calls.push('install')
    inspector.detached(new Error('keep alive timeout'))
    return { target }
  }
  await assert.rejects(verify(assert.fail), /keep alive timeout/)
  assert.deepEqual(calls, ['install', 'stop', 'uninstall'])
})

test('wait for an in-flight start to settle before cleaning up a lost connection', async () => {
  const { apps, inspector, calls, verify } = fixture()
  const release = Promise.withResolvers()
  const started = Promise.withResolvers()
  apps.start = async () => {
    calls.push('start')
    inspector.detached(new Error('disconnected'))
    started.resolve()
    await release.promise
    calls.push('started')
  }
  const pending = assert.rejects(verify(assert.fail), /disconnected/)
  await started.promise
  assert.deepEqual(calls, ['install', 'start'])
  release.resolve()
  await pending
  assert.deepEqual(calls, ['install', 'start', 'started', 'stop', 'uninstall'])
})

test('report both the original failure and the cleanup failure without uninstalling a running app', async () => {
  const { apps, calls, verify } = fixture()
  apps.stop = async () => {
    calls.push('stop')
    throw new Error('stop failed')
  }
  const primary = new Error('test failed')
  await assert.rejects(verify(after => {
    assert.equal(after, 7)
    throw primary
  }), error => error.cause === primary && error.errors[1].message === 'stop failed')
  assert.deepEqual(calls, ['install', 'start', 'stop'])
})

test('successful validation returns its own result after stopping and uninstalling', async () => {
  const { calls, verify } = fixture()
  assert.equal(await verify(cursor => cursor + 1), 8)
  assert.deepEqual(calls, ['install', 'start', 'stop', 'uninstall'])
})

test('cleanup also covers failed direct CDP handshakes without touching an unexpected installation', async () => {
  const { apps, calls } = fixture()
  await assert.rejects(withInstalledApp(apps, target, 'probe.rpk', async () => {
    calls.push('connect')
    throw new Error('handshake failed')
  }), /handshake failed/)
  assert.deepEqual(calls, ['install', 'connect', 'stop', 'uninstall'])
  calls.length = 0
  await assert.rejects(withInstalledApp(apps, target + 'x', 'probe.rpk', assert.fail), /不一致/)
  assert.deepEqual(calls, ['install'])
})
