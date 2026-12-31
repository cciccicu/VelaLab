import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { copyDisk } from '../disk.mjs'

test('preserve logical bytes across empty blocks, block boundaries and a partial last block', async t => {
  const home = await mkdtemp(path.join(tmpdir(), 'official disk '))
  t.after(() => rm(home, { recursive: true, force: true }))
  const block = 1024 * 1024
  for (const positions of [[], [block - 1, block, 3 * block + 15], [0, 4 * block + 32]]) {
    const bytes = Buffer.alloc(4 * block + 33)
    for (const pos of positions) bytes[pos] = 71
    const source = path.join(home, 'template')
    const destination = path.join(home, 'file-' + positions.length)
    await writeFile(source, bytes)
    await copyDisk(source, destination)
    assert.deepEqual(await readFile(destination), bytes)
    await writeFile(destination, 'independent')
    await assert.rejects(copyDisk(source, destination), { code: 'EEXIST' })
    assert.deepEqual(await readFile(source), bytes)
    assert.equal(await readFile(destination, 'utf8'), 'independent')
  }
})
