import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { diffAndReload } from '../diff.mjs'
import { prepareInspector } from '../inspector/broker.mjs'
import { components } from '../inspector/components.mjs'
import { observeConsole } from '../inspector/console.mjs'
import { hotUpdate } from '../inspector/hot.mjs'
import { profile } from '../profile.mjs'
import { waitForGuest } from '../session.mjs'
import { watchProject } from '../watch.mjs'
import { pulseLayout, withPulseInput } from './input.mjs'
import { withDebugInstall, withProbeCheck } from './install.mjs'
import { nextBuild, withPulsePad } from './watch.mjs'

const target = 'org.velalab.pulsepad'

function instrument(source, remember) {
  const logged = source.replace('    this.count++', `    this.count++
    console.log('Pressed', key, this.count)`)
  if (!remember) return logged
  // The app explicitly opts into keeping its own state in memory. It
  // never writes to storage and never reads another app's data.
  return logged.replace('  press(key) {', `  onInit() {
    const saved = this.$app.$def.saved
    if (saved) {
      this.count = saved.count
      this.value = saved.value
    }
  },
  press(key) {`).replace('    this.count++', `    this.count++
    this.$app.$def.saved = { count: this.count, value: this.value }`)
}

async function verify(apps, inspector, page, source, watch, first, launch, touch, { remember, reloadFirst }) {
  const { session } = apps
  const displayed = async () => {
    const tree = await components(inspector)
    return tree.elements
      .filter(e => e.attributes.some(([k, v]) => k === 'class' && ['counter', 'entry'].includes(v)))
      .map(e => e.value)
  }
  async function press(js) {
    const after = inspector.events.cursor
    await touch.one()
    await js.wait(e => e.params?.args?.[0]?.value === 'Pressed', { after, timeout: 30000 })
    return displayed()
  }
  async function shown(after) {
    await inspector.attached({ timeout: 90000 })
    await waitForGuest(session, ({ text }) => text.includes('Page show page_info:name:pages/index'),
      { after, timeout: 60000 })
    return observeConsole(inspector)
  }

  let js = await shown(launch)
  const initial = await press(js)
  assert.deepEqual(initial, ['PulsePad / 1', '1'])
  let base = first
  let previous = initial
  let reloaded, deployment
  if (reloadFirst) {
    await writeFile(page, source.replace('PulsePad', 'TapPad'))
    base = await nextBuild(watch, first.revision)
    const reload = session.log.cursor
    deployment = await diffAndReload(apps, first, base, { timeout: 90000 })
    js = await shown(reload)
    reloaded = await displayed()
    assert.deepEqual(reloaded, ['TapPad / 0', 'Type'])
    previous = await press(js)
    assert.deepEqual(previous, ['TapPad / 1', '1'])
  }
  await writeFile(page, source.replace('PulsePad', 'HotPad').replace('this.count++', 'this.count += 2'))
  const next = await nextBuild(watch, base.revision)
  const receipt = await hotUpdate(apps, inspector, base, next, { timeout: 60000 })
  const updated = await displayed()
  assert.deepEqual(updated, remember ? ['HotPad / 1', '1'] : ['HotPad / 0', 'Type'])
  const clicked = await press(js)
  assert.deepEqual(clicked, remember ? ['HotPad / 3', '11'] : ['HotPad / 2', '1'])
  return { remember, initial, reloaded, previous, updated, clicked, deployment, receipt }
}

function checkDevice(apps) {
  const image = profile(apps.session.device.image.id)
  if (image.inspector !== 'mqtt') throw new Error('热更新测试需要 5.0 镜像')
  pulseLayout(apps.session.device.screen)
}

// Preparing the initial build can take longer than Miwear's startup
// configuration window. Allow the caller to boot only after the build.
export function withHotUpdateProbe(kit, run, { scratch, remember = false, reloadFirst = true } = {}) {
  if (typeof remember !== 'boolean' || typeof reloadFirst !== 'boolean') throw new TypeError('测试选项应为布尔值')
  return withPulsePad(async project => {
    const page = path.join(project, 'src/pages/index/index.ux')
    const source = instrument(await readFile(page, 'utf8'), remember)
    await writeFile(page, source)
    const watch = await watchProject(kit, project, { scratch })
    try {
      const first = await nextBuild(watch)
      return await withProbeCheck(run, async apps => {
        checkDevice(apps)
        if (await apps.info(target)) throw new Error('测试包已安装，请使用空白测试设备')
        const inspector = await prepareInspector(apps.session, target)
        try {
          return await withDebugInstall(apps, inspector, first.file,
            launch => withPulseInput(apps.session, touch =>
              verify(apps, inspector, page, source, watch, first, launch, touch, { remember, reloadFirst })))
        } finally {
          await inspector.close()
        }
      })
    } finally {
      await watch.close()
    }
  }, scratch)
}

export async function verifyHotUpdate(apps, options) {
  checkDevice(apps)
  return withHotUpdateProbe(apps.session.kit, check => check(apps), options)
}
