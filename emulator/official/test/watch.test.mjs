import assert from 'node:assert/strict'
import { mkdir, readdir, rm, stat, writeFile } from 'node:fs/promises'
import path from 'node:path'
import test from 'node:test'
import { watchProject } from '../watch.mjs'
import { withPulsePad } from '../verify/watch.mjs'

test('an incremental worker only accepts default layouts and private output outside the source', () =>
  withPulsePad(async project => {
    const scratch = path.join(project, 'scratch')
    await mkdir(scratch)
    await assert.rejects(watchProject({}, project, { scratch }), /工程之外/)
    assert.deepEqual(await readdir(scratch), [])
    await writeFile(path.join(project, 'quickapp.config.js'), 'throw new Error("not loaded")')
    await assert.rejects(watchProject({}, project), /默认工程/)
  }))

test('a failed worker reports exit, wakes build waiters and cleans its own files', () =>
  withPulsePad(async project => {
    await rm(path.join(project, 'package.json'))
    await writeFile(path.join(project, 'velalab.json'), '{"type":"quickapp"}')
    const watch = await watchProject({ toolkit: path.join(project, 'missing') }, project)
    await assert.rejects(watch.discard('../'), /无效/)
    await assert.rejects(watch.builds.wait(() => true), /已退出/)
    const { code, cleanupError } = await watch.close()
    assert.notEqual(code, 0)
    assert.equal(cleanupError, undefined)
    await assert.rejects(stat(watch.root), { code: 'ENOENT' })
    await stat(path.join(project, 'src', 'app.ux'))
  }))
