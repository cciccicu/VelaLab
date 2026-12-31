import assert from 'node:assert/strict'
import { once } from 'node:events'
import { readFile, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import path from 'node:path'
import { watchProject } from '../watch.mjs'
import { nextBuild, withPulsePad } from './watch.mjs'

export const target = 'org.velalab.pulsepad'

async function instrument(project, port, pre) {
  const manifestFile = path.join(project, 'src/manifest.json')
  const manifest = JSON.parse(await readFile(manifestFile, 'utf8'))
  manifest.features.push({ name: 'system.fetch' })
  if (pre) {
    manifest.features.push({ name: 'system.app' })
    const stats = path.join(project, 'src/pages/stats/stats.ux')
    const source = await readFile(stats, 'utf8')
    await writeFile(stats, source.replace('>Back</text>', '>Exit</text>')
      .replace("import router from '@system.router'", "import app from '@system.app'")
      .replace('router.back()', 'app.terminate()'))
  }
  await writeFile(manifestFile, JSON.stringify(manifest, null, 2))
  const page = path.join(project, 'src/pages/index/index.ux')
  const source = await readFile(page, 'utf8')
  await writeFile(page, source
    .replace('import router', "import fetch from '@system.fetch'\nimport router")
    .replace('    this.count++', `    this.count++
    console.log('Pressed', key, this.count)
    const url = 'http://10.0.2.2:${port}/pulse?id=' + this.count
    fetch.fetch({
      url: url,
      method: 'GET',
      success(response) { console.log('Fetch completed', response.code, response.data) },
      fail(error, code) { console.error('Fetch failed',code, error) }
    })`))
}

// Keep the loopback endpoint and the matching compiled app alive together.
// The caller may boot a device before consuming the verified build.
export function withInspectorProject(kit, pre, run, scratch) {
  return withPulsePad(async project => {
    const requests = []
    const server = createServer((req, res) => {
      requests.push(req.url)
      res.writeHead(200, { 'Content-Type': 'application/json' })
      res.end('{"ok":"VelaLab"}')
    })
    server.listen(0, '127.0.0.1')
    await once(server, 'listening')
    let watch
    try {
      await instrument(project, server.address().port, pre)
      watch = await watchProject(kit, project, { scratch })
      const first = await nextBuild(watch)
      return await run(async () => {
        const bundle = await watch.readFull(first)
        assert.equal(bundle.target, target)
        return { file: first.file, bundle, requests }
      })
    } finally {
      server.close()
      await watch?.close()
    }
  }, scratch)
}
