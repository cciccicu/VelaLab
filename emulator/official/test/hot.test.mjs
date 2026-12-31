import assert from 'node:assert/strict'
import { hash } from 'node:crypto'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { Events } from '../events.mjs'
import { hotUpdate } from '../inspector/hot.mjs'
import { Inspector } from '../inspector/protocol.mjs'

const target = 'org.velalab.pulsepad'
const line = (action, message, thread = 76) => ({
  text: `[   10.000] [${thread}] [  INFO] [ap] [AIOTJS] [${action}:123] ${message}`
})
const show = (thread, route = 'pages/index') => line('show', `Page show page_info:name:${route},component:index`, thread)
const hidden = line('hide', 'Page hide page_info:name:pages/index,component:index')
const executed = line('execute', 'HMR_setScriptSource')

async function fixture(t, key = 'pages/index/index.js') {
  const home = await mkdtemp(path.join(tmpdir(), 'official hot '))
  t.after(() => rm(home, { recursive: true, force: true }))
  const manifest = JSON.stringify({ package: target })
  const bundle = value => ({ 'manifest.json': manifest, [key]: value })
  class Archive {
    constructor(data) { this.data = JSON.parse(data.toString()) }
    getEntries() {
      return Object.entries(this.data).map(([entryName, value]) =>
        ({ entryName, header: { attr: 0 }, getData: () => Buffer.from(value) }))
    }
  }
  const first = { root: home, revision: 1, file: path.join(home, 'a') }
  const next = { root: home, revision: 2, base: 1, file: path.join(home, 'b'), diff: path.join(home, 'diff') }
  async function snapshot(file, entries) {
    const bytes = JSON.stringify(entries)
    await writeFile(file, bytes)
    return hash('sha256', bytes)
  }
  first.fullSha256 = await snapshot(first.file, bundle('first'))
  next.fullSha256 = await snapshot(next.file, bundle('next'))
  next.diffSha256 = await snapshot(next.diff, { [key]: 'next' })
  const writes = []
  let installed = bundle('first')
  const session = {
    device: { home, image: { id: 'vela-watch-5.0' } }, log: new Events(10),
    kit: { fromController: () => Archive },
    async pull(directory, local) {
      assert.equal(directory, '/data/app/' + target)
      for (const [name, content] of Object.entries(installed)) {
        const file = path.join(local, name)
        await mkdir(path.dirname(file), { recursive: true })
        await writeFile(file, content)
      }
    },
    async push() { writes.push('uploaded') },
    async shell(command) {
      if (command.startsWith('unzip ')) installed = bundle('next')
      return { stdout: '', stderr: '' }
    }
  }
  session.log.append(line('run', `Launching App - hap://app/${target} ...`))
  session.log.append(show())
  const apps = {
    session,
    async info() { return { path: '/data/app/' + target } },
    async task() { return { state: 'resumed' } }
  }
  function attach(owner, send) {
    const inspector = new Inspector(target, send, async () => {}, owner)
    inspector.subscribed()
    inspector.receive({ method: 'App.started', data: { packagename: target } })
    return inspector
  }
  return { apps, session, first, next, writes, attach }
}

test('a replaced hot update cannot write files or publish a debugger command', async t => {
  const { apps, session, attach, first, next, writes } = await fixture(t)
  const inspector = attach(session, () => assert.fail('unexpected debugger command'))
  await writeFile(next.diff, 'other')
  await assert.rejects(hotUpdate(apps, inspector, first, next), /差异包不符/)
  assert.deepEqual(writes, [])
})

test('a second VVD with the same package cannot receive or apply the update', async t => {
  const { apps, attach, first, next, writes } = await fixture(t)
  await assert.rejects(hotUpdate(apps, attach({}), first, next), /同一设备/)
  assert.deepEqual(writes, [])
})

test('non-page changes cannot be published as a page hot update', async t => {
  const { apps, session, attach, first, next, writes } = await fixture(t, 'app.js')
  await assert.rejects(hotUpdate(apps, attach(session), first, next), /页面脚本/)
  assert.deepEqual(writes, [])
})

test('publishing without runtime evidence is reported separately from a verified file push', async t => {
  const { apps, session, attach, first, next, writes } = await fixture(t)
  const inspector = attach(session, async message => {
    assert.equal(message.method, 'HMR.setScriptSource')
    assert.equal(message.params.content, 'next')
  })
  await assert.rejects(hotUpdate(apps, inspector, first, next, { timeout: 30 }),
    error => error.diff?.revision === 2 && error.cause.message.includes('超时'))
  assert.deepEqual(writes, ['uploaded'])
})

test('a change to an inactive page requires a separate deployment choice', async t => {
  const { apps, session, attach, first, next, writes } = await fixture(t, 'pages/stats/stats.js')
  await assert.rejects(hotUpdate(apps, attach(session), first, next), /打开/)
  assert.deepEqual(writes, [])
})

test('another app and console output cannot make a hidden page eligible', async t => {
  const { apps, session, attach, first, next, writes } = await fixture(t)
  session.log.append(hidden)
  session.log.append(show(94))
  session.log.append({ text: '[quickapp] console ' + show().text })
  await assert.rejects(hotUpdate(apps, attach(session), first, next), /打开/)
  assert.deepEqual(writes, [])
})

test('navigation during upload prevents sending HMR even if the route matches again', async t => {
  const { apps, session, attach, first, next } = await fixture(t)
  session.push = async () => {
    session.log.append(hidden)
    session.log.append(show())
  }
  const inspector = attach(session, () => assert.fail('unexpected debugger command'))
  await assert.rejects(hotUpdate(apps, inspector, first, next),
    error => error.diff?.revision === 2 && /部署期间/.test(error.cause.message))
})

test('HMR from another thread cannot confirm a file update', async t => {
  const { apps, session, attach, first, next } = await fixture(t)
  const inspector = attach(session, async message => {
    assert.equal(message.method, 'HMR.setScriptSource')
    session.log.append(line('execute', 'HMR_setScriptSource', 94))
    session.log.append(show(94))
  })
  await assert.rejects(hotUpdate(apps, inspector, first, next, { timeout: 30 }),
    error => error.diff?.revision === 2 && /超时/.test(error.cause.message))
})

test('a relaunch during notification invalidates even a matching execution log', async t => {
  const { apps, session, attach, first, next } = await fixture(t)
  const inspector = attach(session, async message => {
    assert.equal(message.method, 'HMR.setScriptSource')
    session.log.append(line('run', `Launching App - hap://app/${target} ...`, 94))
    session.log.append(executed)
    session.log.append(show())
  })
  await assert.rejects(hotUpdate(apps, inspector, first, next),
    error => error.diff?.revision === 2 && /应用或页面已改变/.test(error.cause.message))
})

test('a different route after execution cannot be masked by later navigation', async t => {
  const { apps, session, attach, first, next } = await fixture(t)
  const inspector = attach(session, async message => {
    assert.equal(message.method, 'HMR.setScriptSource')
    session.log.append(executed)
    session.log.append(show(76, 'pages/stats'))
    session.log.append(show())
  })
  await assert.rejects(hotUpdate(apps, inspector, first, next),
    error => error.diff?.revision === 2 && /页面与目标不符/.test(error.cause.message))
})

test('navigation while fetching the refreshed DOM leaves HMR unconfirmed', async t => {
  const { apps, session, attach, first, next } = await fixture(t)
  const inspector = attach(session, async message => {
    if (message.method === 'HMR.setScriptSource') {
      session.log.append(executed)
      session.log.append(show())
    } else {
      session.log.append(hidden)
      inspector.receive({ id: message.id, result: { root: { nodeType: 9, children: [{ nodeType: 1 }] } } })
    }
  })
  await assert.rejects(hotUpdate(apps, inspector, first, next),
    error => error.diff?.revision === 2 && /读取组件树期间/.test(error.cause.message))
})

test('a re-rendered page is confirmed without depending on a debugger notification', async t => {
  const { apps, session, attach, first, next } = await fixture(t)
  const inspector = attach(session, async message => {
    if (message.method === 'HMR.setScriptSource') {
      session.log.append(executed)
      session.log.append(hidden)
      session.log.append(show())
    } else {
      assert.equal(message.method, 'DOM.getDocument')
      inspector.receive({ id: message.id, result: { root: { nodeType: 9, children: [{ nodeType: 1 }] } } })
    }
  })
  const receipt = await hotUpdate(apps, inspector, first, next)
  assert.equal(receipt.route, 'pages/index')
  assert.equal(receipt.elements, 1)
  assert.equal(receipt.scriptId, undefined)
})

for (const id of ['vela-miwear-watch-5.0', 'vela-miwear-watch-5.0-beta']) {
  test(`${id} hot update requires the XMS foreground state on the selected VVD`,
    t => checkForeground(t, id))
}

async function checkForeground(t, id) {
  const { apps, session, attach, first, next, writes } = await fixture(t)
  session.device.image.id = id
  const inspector = attach(session, async message => {
    if (message.method === 'HMR.setScriptSource') {
      session.log.append(executed)
      session.log.append(hidden)
      session.log.append(show())
    } else {
      inspector.receive({ id: message.id, result: { root: { nodeType: 9, children: [{ nodeType: 1 }] } } })
    }
  })
  await assert.rejects(hotUpdate(apps, inspector, first, next), /运行/)
  assert.deepEqual(writes, [])
  apps.task = async () => ({ state: 'foreground' })
  assert.equal((await hotUpdate(apps, inspector, first, next)).route, 'pages/index')
}

test('a 4.0 XMS deployment path does not imply MQTT hot update support', async t => {
  const { apps, session, attach, first, next, writes } = await fixture(t)
  session.device.image.id = 'vela-release-4.0'
  apps.task = async () => ({ state: 'foreground' })
  await assert.rejects(hotUpdate(apps, attach(session), first, next), /5.0/)
  assert.deepEqual(writes, [])
})
