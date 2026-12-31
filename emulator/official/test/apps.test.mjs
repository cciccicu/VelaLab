import assert from 'node:assert/strict'
import test from 'node:test'
import { watchApps } from '../apps.mjs'
import { Events } from '../events.mjs'

const target = 'org.velalab.pulsepad'
const entry = 'QuickActivity'
const marker = { text: '[AMS] start activity, target: action:action.system.BOOT_GUIDE flag:0' }
const activity = state => ({ text: `[AMS] reportActivityStatus called by ${target}/${entry} [${state}]` })

function fake(handler) {
  const log = new Events(30)
  const commands = []
  const session = {
    device: { image: { id: 'vela-watch-5.0' } }, log, commands,
    async shell(command) {
      commands.push(command)
      return { stdout: handler(command, log), stderr: '' }
    }
  }
  return session
}

function dump(state) {
  const task = state ? `Tag [61] {${target}}:\n\t${target}/${entry} [${state}]` : ''
  return `\x1b[31mforeground task:\x1b[0m\n${task}\nServices Information:\n${target}/Service [active]`
}

test('do not issue pm/am on SDK Boot completed, and reject unrecognized task output', async () => {
  const session = fake(() => 'Command execution error')
  session.log.append({ text: 'Boot completed' })
  const open = watchApps(session)
  await Promise.resolve()
  assert.deepEqual(session.commands, [])
  session.log.append(marker)
  await assert.rejects(open, /am dump/)
  assert.deepEqual(session.commands, ['am dump'])
  session.device.image.id = 'vela-miwear-watch-5.0'
  await assert.rejects(watchApps(session), /vela-watch-5.0/)
})

test('reload requires our own destroyed and resumed events and ignores independent services', async () => {
  let state = 'resumed'
  const session = fake((command, log) => {
    switch (command) {
      case 'am dump': return dump(state)
      case `am stop ${target}`:
        log.append(activity('paused'))
        log.append(activity('resumed'))
        log.append(activity('destroyed'))
        state = null
        return ''
      case `pm get ${target}`:
        return `{\n\x1b[33m package: ${target}\x1b[0m\n appType: QUICKAPP\n versionName: 1.0\n entry: ${entry}\n}`
      case `am start ${target}`:
        log.append({ text: 'reportActivityStatus called by com.other.app/QuickActivity [resumed]' })
        log.append(activity('resumed'))
        state = 'resumed'
        return ''
      default: assert.fail('unexpected command ' + command)
    }
  })
  session.log.append(marker)
  const apps = await watchApps(session)
  assert.equal((await apps.start(target)).changed, false)
  await assert.rejects(apps.uninstall(target), /停止快应用/)
  const { previous, current } = await apps.reload(target)
  assert.equal(previous.task, null)
  assert.deepEqual(current.task, { target, activity: entry, state: 'resumed' })
  assert.equal(current.evidence, activity('resumed').text)
  assert.deepEqual(session.commands.filter(cmd => /^am (start|stop)/.test(cmd)),
    [`am stop ${target}`, `am start ${target}`])
})

test('a different package or a stale event cannot satisfy a stop', async () => {
  const session = fake((command, log) => {
    if (command === 'am dump') return dump('resumed')
    log.append({ text: 'reportActivityStatus called by org.velalab.pulsepad2/QuickActivity [destroyed]' })
    return ''
  })
  session.log.append(marker)
  session.log.append(activity('destroyed'))
  const apps = await watchApps(session)
  await assert.rejects(apps.stop(target, { timeout: 5 }), /超时/)
  assert.equal(session.commands.filter(cmd => cmd === `am stop ${target}`).length, 1)
})

test('a guest reset invalidates an in-flight reload before a subsequent boot can answer', async () => {
  const guest = new AbortController()
  const session = fake((command, log) => {
    if (command === 'am dump') return dump('resumed')
    assert.equal(command, 'am stop ' + target)
    guest.abort(new Error('system reset'))
    log.append(activity('destroyed'))
    return ''
  })
  session.guestLifetime = guest.signal
  session.log.append(marker)
  const apps = await watchApps(session)
  await assert.rejects(apps.reload(target), /system reset/)
  assert.deepEqual(session.commands, ['am dump', 'am dump', 'am stop ' + target])
})

test('do not choose between two activities of one package or accept a different resumed entry', async () => {
  let state = dump('resumed').replace('Services Information:', `\t${target}/Other [stoped]\nServices Information:`)
  const session = fake((command, log) => {
    if (command === 'am dump') return state
    if (command === `pm get ${target}`) return `package: ${target}\nappType: QUICKAPP\nentry: ${entry}`
    assert.equal(command, `am start ${target}`)
    log.append(activity('resumed'))
    state = dump('resumed').replace(entry, 'Other')
    return ''
  })
  session.log.append(marker)
  const apps = await watchApps(session)
  await assert.rejects(apps.stop(target), /多个/)
  assert.deepEqual(session.commands, ['am dump', 'am dump'])
  state = dump()
  await assert.rejects(apps.start(target), /am dump 未确认.*QuickActivity/)
  assert.equal(session.commands.filter(command => command !== 'am dump').length, 2)
})

test('preserve the selected activity creation timeout even after a late lifecycle event', async () => {
  for (const terminal of ['destroyed', 'resumed', null]) {
    const session = fake((command, log) => {
      if (command === 'am dump') return dump()
      if (command.startsWith('pm get')) return `package: ${target}\nappType: QUICKAPP\nentry: ${entry}`
      assert.equal(command, 'am start ' + target)
      log.append({ text: `[AMS] wait Activity ${target}/${entry}[creating] reporting timeout!` })
      if (terminal) log.append(activity(terminal))
      return ''
    })
    session.log.append(marker)
    const apps = await watchApps(session)
    await assert.rejects(apps.start(target, { timeout: 15 }), error =>
      error.message.includes('reporting timeout!') && error.message.includes(terminal ?? '超时'))
    assert.equal(session.commands.filter(cmd => cmd.startsWith('am start')).length, 1)
  }
})

test('correlate the Inspector startup warning only with a matching activity, thread and AMS timeout', async () => {
  const warning = thread => `[${thread}] [  INFO] [ap] [AIOTJS] [addApp:108] inspector server is not work`
  const scheduled = name => `[87] [  INFO] [ap] [AMS] scheduleLaunchActivity package:${name} activity:${entry} token[0x123]`
  for (const [name, thread, timeout, correlated] of [
    [target, 87, true, true],
    [target + '2', 87, true, false],
    [target, 187, true, false],
    [target, 87, false, false]
  ]) {
    let state
    const session = fake((command, log) => {
      if (command === 'am dump') return dump(state)
      if (command.startsWith('pm get')) return `package: ${target}\nappType: QUICKAPP\nentry: ${entry}`
      assert.equal(command, 'am start ' + target)
      log.append({ text: scheduled(name) })
      if (timeout) log.append({ text: `[AMS] wait Activity ${target}/${entry}[creating] reporting timeout!` })
      log.append({ text: warning(thread) })
      state = timeout ? 'destroyed' : 'resumed'
      log.append(activity(state))
      return ''
    })
    session.log.append(marker)
    session.log.append({ text: scheduled(target) })
    const apps = await watchApps(session)
    if (timeout) {
      await assert.rejects(apps.start(target), error =>
        error.message.includes('reporting timeout!') && error.message.endsWith('[destroyed]') &&
        error.message.includes('inspector server') === correlated)
    } else {
      assert.equal((await apps.start(target)).task.state, 'resumed')
    }
    assert.equal(session.commands.filter(command => command.startsWith('am start')).length, 1)
  }
})

function background(initial, transition = () => dump('resumed')) {
  let listing = initial
  const session = fake((command, log) => {
    if (command === 'am dump') return listing
    if (command === `pm get ${target}`) return `package: ${target}\nappType: QUICKAPP\nentry: ${entry}`
    assert.equal(command, `am start ${target}`)
    listing = transition(log)
    log.append(activity('resumed'))
    return ''
  })
  session.log.append(marker)
  return session
}

test('resume an existing background activity once and preserve its AMS tag', async () => {
  const session = background(dump('stoped'), log => {
    log.append({ text: '[AMS] reportActivityStatus called by org.other.app/QuickActivity [created]' })
    log.append(activity('started'))
    return dump('resumed')
  })
  const apps = await watchApps(session)
  await assert.rejects(apps.start(target), /无法确认新启动/)
  const result = await apps.resume(target)
  assert.equal(result.changed, true)
  assert.equal(result.tag, '61')
  assert.equal(result.task.state, 'resumed')
  assert.equal(result.evidence, activity('resumed').text)
  assert.deepEqual(await apps.resume(target), { target, task: result.task, tag: result.tag, changed: false })
  assert.deepEqual(session.commands.filter(s => s.startsWith('am start')), [`am start ${target}`])
})

test('resume never starts an absent, mismatched, untagged or transitioning task', async () => {
  for (const state of [dump(), dump('paused'), dump('stoped').replace(entry, 'Other'),
    dump('stoped').replace('Tag [61]', 'Task'), dump('stoped').replace(`{${target}}`, '{org.other.app}')]) {
    const session = background(state)
    const apps = await watchApps(session)
    await assert.rejects(apps.resume(target), /未确认/)
    assert.deepEqual(session.commands, ['am dump', `pm get ${target}`, 'am dump'])
  }
})

test('do not report task continuity across creation, destruction or a changed AMS tag', async () => {
  for (const event of [activity('created'), activity('destroyed'), undefined,
    { text: `[AMS] scheduleLaunchActivity package:${target} activity:${entry} token[0x123]` }]) {
    const session = background(dump('stoped'), log => {
      if (event) log.append(event)
      return event ? dump('resumed') : dump('resumed').replace('[61]', '[71]')
    })
    const apps = await watchApps(session)
    await assert.rejects(apps.resume(target), /未确认恢复原任务|destroyed/)
    assert.equal(session.commands.filter(s => s.startsWith('am start')).length, 1)
  }
})
