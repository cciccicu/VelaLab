import assert from 'node:assert/strict'
import { tmpdir } from 'node:os'
import test from 'node:test'
import { Events } from '../events.mjs'
import { miwearApps } from '../miwear.mjs'
import { captureListings } from './listing-fixture.mjs'

const target = 'org.velalab.pulsepad'
const stopped = `[40] [ap] [qapp] quickapp_state_trans: ${target}: [closing]-->[stopped]`
const idle = 'PID GROUP PRI POLICY TYPE COMMAND\n  40 40 100 FIFO task home\n'
const running = idle + ' 481 481 100 FIFO task ' + target + '\n'

async function fixture(sample, capacity = 32) {
  const guest = new AbortController()
  const log = new Events(capacity)
  const emit = text => log.append({ text })
  const commands = []
  const session = {
    device: { image: { id: 'vela-miwear-watch-5.0' }, home: tmpdir() },
    status: () => ({ serial: 'emulator-5554', installerMarker: 'rpk installer init done' }),
    log, guestLifetime: guest.signal,
    async shell(cmd) {
      commands.push(cmd)
      assert.equal(cmd, 'am stop ' + target)
      emit(stopped)
      return { stdout: '', stderr: '' }
    }
  }
  let count = 0
  captureListings(session, cmd => {
    assert.equal(cmd, 'ps')
    commands.push(cmd)
    return sample(++count, emit, guest)
  })
  const apps = await miwearApps(session)
  return { emit, commands, stop: () => apps.stop(target) }
}

test('a self-exit during the ps transfer needs a fresh process list and no second stop', async () => {
  const app = await fixture((n, emit) => {
    if (n === 1) emit(stopped)
    return n === 1 ? running : idle
  })
  assert.deepEqual(await app.stop(), { target, task: null, changed: false })
  assert.deepEqual(app.commands, ['ps', 'ps'])
})

test('ignore exit events from another package and events before this stop query', async () => {
  const app = await fixture((n, emit) => {
    if (n === 1) emit(stopped.replace(target, target + '2'))
    return n === 1 ? running : idle
  })
  app.emit(stopped)
  assert.equal((await app.stop()).changed, true)
  assert.deepEqual(app.commands, ['ps', 'am stop ' + target, 'ps'])
})

test('refuse an app replacement even with the same PID during either observation', async () => {
  for (const when of [1, 2]) {
    const app = await fixture((n, emit) => {
      if (n === 1) emit(stopped)
      if (n === when) emit(`quickapp_state_trans: ${target}: [stopped]-->[launching]`)
      return running
    })
    await assert.rejects(app.stop(), /已切换/)
    assert.deepEqual(app.commands, Array(when).fill('ps'))
  }
})

test('a remaining process or an unsuccessful second read cannot confirm an exit', async () => {
  for (const [result, problem] of [
    [running, /进程列表/], [new Error('pull failed'), /pull failed/],
    ['nsh: ps: not found\n', /进程列表/], [idle.trimEnd(), /缺少结尾/]
  ]) {
    const app = await fixture((n, emit) => {
      if (n === 1) emit(stopped)
      return n === 1 ? running : result
    })
    await assert.rejects(app.stop(), problem)
    assert.deepEqual(app.commands, ['ps', 'ps'])
  }
})

test('a guest reset or a lost event window invalidates the observation', async () => {
  for (const reset of [true, false]) {
    const app = await fixture((n, emit, guest) => {
      if (n === 1) emit(stopped)
      else if (reset) guest.abort(new Error('interrupted'))
      else {
        emit('newer')
        emit('latest')
      }
      return n === 1 ? running : idle
    }, 2)
    await assert.rejects(app.stop(), reset ? /interrupted/ : /已被覆盖/)
    assert.deepEqual(app.commands, ['ps', 'ps'])
  }
})
