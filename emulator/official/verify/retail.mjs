import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { changesBetween } from '../diff.mjs'
import { readBuildRpk } from '../rpk.mjs'
import { watchProject } from '../watch.mjs'
import { nextBuild, withPulsePad } from './watch.mjs'

// Generate three complete development RPKs for an explicit, separate
// retail-firmware test. Only pass checked full bytes out of this fixture.
export function withRetailBuilds(kit, run, { scratch } = {}) {
  return withPulsePad(async project => {
    const config = path.join(project, 'src/manifest.json')
    const page = path.join(project, 'src/pages/index/index.ux')
    const manifest = JSON.parse(await readFile(config, 'utf8'))
    manifest.package = 'org.velalab.retail'
    await writeFile(config, JSON.stringify(manifest, null, 2))
    const watch = await watchProject(kit, project, { scratch })
    try {
      async function build(after, title) {
        const result = await nextBuild(watch, after)
        const bundle = await watch.readFull(result)
        assert.equal(bundle.target, manifest.package)
        assert.equal(bundle.manifest.versionCode, manifest.versionCode)
        assert(bundle.files.get('pages/index/index.js').getData().toString().includes(title))
        return { revision: result.revision, bytes: bundle.bytes, name: `${title}-${manifest.versionCode}.rpk` }
      }
      const first = await build(0, 'PulsePad')
      const source = await readFile(page, 'utf8')
      await writeFile(page, source.replace('PulsePad', 'TapPad'))
      const edit = await build(first.revision, 'TapPad')
      manifest.versionCode = 2
      manifest.versionName = '1.1'
      await writeFile(config, JSON.stringify(manifest, null, 2))
      const upgrade = await build(edit.revision, 'TapPad')
      return await run([first, edit, upgrade])
    } finally {
      await watch.close()
    }
  }, scratch)
}

// Compare compiler outputs on the host only. An app.ux patch can contain
// both app.js and manifest.json while omitting every page of the app.
export function verifyPackageRoles(kit, { scratch } = {}) {
  return withPulsePad(async project => {
    const config = path.join(project, 'src/manifest.json')
    const manifest = JSON.parse(await readFile(config, 'utf8'))
    manifest.package = 'org.velalab.deployment'
    await writeFile(config, JSON.stringify(manifest, null, 2))
    const watch = await watchProject(kit, project, { scratch })
    try {
      let build = await nextBuild(watch)
      let previous = await watch.readFull(build)
      const reports = []
      for (const [name, original, replacement, changed] of [
        ['pages/index/index.ux', 'PulsePad', 'TapPad', 'pages/index/index.js'],
        ['app.ux', 'export default {}', "export default { onCreate() { console.log('VelaLab Probe') } }", 'app.js']
      ]) {
        const source = path.join(project, 'src', name)
        await writeFile(source, (await readFile(source, 'utf8')).replace(original, replacement))
        build = await nextBuild(watch, build.revision)
        const full = await watch.readFull(build)
        const patch = await readBuildRpk(kit, build, { diffFor: full.target })
        assert.deepEqual(changesBetween(previous, full, patch), [changed])
        assert(patch.files.has('manifest.json'))
        assert.equal(patch.files.has('app.js'), changed === 'app.js')
        const omitted = [...full.files.keys()].filter(key => !patch.files.has(key))
        assert(omitted.includes('pages/stats/stats.js'))
        const cert = bundle => bundle.files.get('META-INF/CERT').getData()
        reports.push({ name, full: full.bytes.length, patch: patch.bytes.length,
          files: [...patch.files.keys()], omitted, sameCertificateEntry: cert(full).equals(cert(patch)) })
        previous = full
      }
      return reports
    } finally {
      await watch.close()
    }
  }, scratch)
}
