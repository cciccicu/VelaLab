import assert from 'node:assert/strict'
import { mkdtemp, readdir, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { enumerateCommands, parseHelp, readListing } from '../nsh.mjs'
import { captureListings } from './listing-fixture.mjs'

test('retain NSH punctuation and separate applications without running any of them', async () => {
  const session = { device: { home: tmpdir() } }
  let output = '\x1b[Khelp usage:  help [-v] [<cmd>]\r\n\n  .   [   ?   help\n  test\nBuiltin Apps:\n   pm    am   test   pm\n'
  const files = captureListings(session, cmd => {
    assert.equal(cmd, 'help')
    return output
  })
  assert.deepEqual(await enumerateCommands(session), {
    commands: ['.', '[', '?', 'help', 'test'], apps: ['pm', 'am', 'test']
  })
  output = output.slice(0, -3)
  await assert.rejects(enumerateCommands(session), /缺少结尾/)
  assert.equal(files.size, 0)
  assert.deepEqual(parseHelp('help usage: help\n   help').apps, [])
})

test('reject unsupported help output and interleaved prompts', () => {
  for (const input of ['not found', 'help usage: help\n   .', 'help usage: help\n  help\n n> exit']) {
    assert.throws(() => parseHelp(input))
  }
})

test('read a complete device listing once and remove staging on truncated or failed pulls', async t => {
  const home = await mkdtemp(path.join(tmpdir(), 'nsh-test-'))
  t.after(() => rm(home, { recursive: true, force: true }))
  const session = { device: { home } }
  const data = 'PID GROUP\n' + '1 1 task\n'.repeat(300) + '123 123 sh -c ps\n'
  let value = data, calls = 0
  const files = captureListings(session, cmd => {
    calls++
    assert.equal(cmd, 'ps')
    return value
  })
  assert.equal(await readListing(session, 'ps'), data.trim())
  value = data.slice(0, 2560)
  await assert.rejects(readListing(session, 'ps'), /缺少结尾/)
  value = new Error('ADB unavailable')
  await assert.rejects(readListing(session, 'ps'), /ADB unavailable/)
  await assert.rejects(readListing(session, 'ps > file'), /不支持/)
  await assert.rejects(readListing(session, 'ps', { signal: AbortSignal.abort() }), /aborted/)
  assert.equal(calls, 3)
  assert.equal(files.size, 0)
  assert.deepEqual(await readdir(home), [])
})
