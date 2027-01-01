import assert from 'node:assert/strict'
import { cp, mkdir, mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { readBuildRpk } from '../rpk.mjs'
import { watchProject } from '../watch.mjs'

export async function withPulsePad(run, scratch = tmpdir()) {
  const project = await mkdtemp(path.resolve(scratch, '.pulsepad-'))
  try {
    const example = new URL('../../../tests/fixtures/quickapp/pulsepad/', import.meta.url)
    for (const entry of ['src', 'package.json']) {
      await cp(new URL(entry, example), path.join(project, entry), { recursive: true })
    }
    return await run(project)
  } finally {
    await rm(project, { recursive: true, force: true })
  }
}

export async function nextBuild(watch, after = 0) {
  const { value } = await watch.builds.wait(() => true, { after, timeout: 300000 })
  if (value.error) throw new Error(value.error)
  return value
}

// An opt-in integration check with real 2.0.5 dependencies, no SDK image.
export function verifyWatch(kit, scratch = tmpdir()) {
  return withPulsePad(async project => {
    const marker = path.join(project, 'dist', 'keep.txt')
    await mkdir(path.dirname(marker))
    await writeFile(marker, 'do not replace')
    const watch = await watchProject(kit, project, { scratch })
    const page = path.join(project, 'src', 'pages', 'index', 'index.ux')
    const manifest = path.join(project, 'src', 'manifest.json')
    const asset = path.join(project, 'src', 'common', 'text.txt')
    try {
      const first = await nextBuild(watch)
      const previous = await readFile(first.file)
      const text = await readFile(page, 'utf8')
      await writeFile(page, text.replace('PulsePad', 'TapPad'))
      const update = await nextBuild(watch, first.revision)
      assert.equal(update.base, first.revision)
      assert.equal(update.mode, 'incremental')
      assert.deepEqual(update.selected, [path.relative(project, page)])
      const full = await watch.readFull(update)
      const diff = await readBuildRpk(kit, update, { diffFor: full.target })
      assert.match(diff.files.get('pages/index/index.js').getData().toString(), /TapPad/)
      assert(full.files.has('app.js'))
      await assert.rejects(watch.readFull({ ...update, file: update.diff }), /构建回执/)
      assert.deepEqual(await readFile(first.file), previous)
      await watch.discard(first.revision)
      await assert.rejects(stat(first.file), { code: 'ENOENT' })
      await assert.rejects(watch.readFull(first), { code: 'ENOENT' })

      const valid = await readFile(manifest, 'utf8')
      await writeFile(manifest, '{')
      const { value: broken } = await watch.builds.wait(() => true, { after: update.revision, timeout: 60000 })
      assert.match(broken.error, /manifest\.json/)
      assert.equal(broken.file, undefined)
      await assert.rejects(watch.readFull(broken), /构建回执/)
      await writeFile(manifest, valid)
      const fixed = await nextBuild(watch, broken.revision)
      assert.equal(fixed.base, update.revision)
      assert.equal(fixed.mode, 'refresh')

      await writeFile(asset, 'Hello')
      const add = await nextBuild(watch, fixed.revision)
      assert((await watch.readFull(add)).files.has('common/text.txt'))
      await rm(asset)
      const remove = await nextBuild(watch, add.revision)
      assert(!(await watch.readFull(remove)).files.has('common/text.txt'))
      assert.equal(await readFile(marker, 'utf8'), 'do not replace')
      // Swap only the disposable test artifacts, after their last use.
      await writeFile(update.file, diff.bytes)
      await writeFile(update.diff, full.bytes)
      await assert.rejects(watch.readFull(update), /完整包不符/)
      await assert.rejects(readBuildRpk(kit, update, { diffFor: full.target }), /差异包不符/)
      return { revisions: remove.revision, full: previous.length, diff: diff.bytes.length, selected: update.selected }
    } finally {
      const exit = await watch.close()
      assert.equal(exit.code, 0, exit.failure?.message)
      assert.equal(exit.cleanupError, undefined)
      await assert.rejects(stat(watch.root), { code: 'ENOENT' })
    }
  }, scratch)
}
