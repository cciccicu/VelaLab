import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { Events } from '../events.mjs'
import { startWithAddress } from '../inspector/address.mjs'
import { captureListings } from './listing-fixture.mjs'

const target = 'org.velalab.exitprobe'
const address = '10.0.2.15:101'
const remote = '/data/debugger_ip.cfg'

async function fixture(t) {
  const home = await mkdtemp(path.join(tmpdir(), 'release-address-'))
  t.after(() => rm(home, { recursive: true, force: true }))
  await writeFile(path.join(home, 'debugger_ip.cfg'), address + '\n')
  const log = new Events(16)
  const session = {
    log, kit: { assets: home }, device: { home, image: { id: 'vela-release-4.0' } },
    status: () => ({ legacyPort: '35214' }),
    async push(local, name) {
      assert.equal(name, remote)
      assert.equal(this.config, undefined)
      this.config = await readFile(local, 'utf8')
    },
    async pull(name, local) {
      assert.equal(name, remote)
      await writeFile(local, this.config)
    },
    async shell(cmd) {
      assert.equal(cmd, 'rm ' + remote)
      assert.equal(this.config, address + '\n')
      this.config = undefined
      return { stdout: '', stderr: '' }
    }
  }
  captureListings(session, cmd => {
    assert.equal(cmd, 'ls /data')
    return '/data:\n' + (session.config ? ' debugger_ip.cfg\n' : '')
  })
  const start = async (pkg = target) => {
    assert.equal(session.config, address + '\n')
    log.append({ text: "[28] [ap] [AIOTJS] [init_debugger_ip:48] Set debugger ip: '" + address })
    const context = '[139] [ap] [AIOTJS] '
    log.append({ text: context + 'start cdp server success.' })
    log.append({ text: context + 'Launching App - hap://app/' + pkg + ' ...' })
    log.append({ text: context + 'wait show_event_sem_ OK' })
    return { task: { pid: 139 } }
  }
  return { session, start }
}

test('verify the observed Miwear 4.0 thread and clear only the exact staged address', async t => {
  const { session, start } = await fixture(t)
  const result = await startWithAddress(session, target, start)
  assert.match(result.debugger.evidence, /start cdp server success/)
  assert.equal(session.config, undefined)
  await assert.rejects(startWithAddress(session, target, () => start(target + 'x')), /所选 Miwear/)
  assert.equal(session.config, undefined)
  await assert.rejects(startWithAddress(session, target, async () => { throw new Error('no app') }), /no app/)
  assert.equal(session.config, undefined)
  session.device.image.id = 'vela-miwear-watch-5.0'
  await assert.rejects(startWithAddress(session, target, assert.fail), /Miwear 4.0/)
})

test('preserve a prior or replaced config and retain both startup and cleanup errors', async t => {
  const { session } = await fixture(t)
  session.config = 'other'
  await assert.rejects(startWithAddress(session, target, assert.fail), /已有调试配置/)
  assert.equal(session.config, 'other')
  session.config = undefined
  await assert.rejects(startWithAddress(session, target, async () => {
    session.config = 'replacement'
    throw new Error('failed to launch')
  }), error => {
    assert(error instanceof AggregateError)
    assert.match(error.cause.message, /failed to launch/)
    assert.match(error.errors[1].message, /调试配置已变化/)
    return true
  })
  assert.equal(session.config, 'replacement')
})
