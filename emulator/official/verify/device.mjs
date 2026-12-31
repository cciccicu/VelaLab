import { readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { stripVTControlCharacters } from 'node:util'
import { readRpk } from '../rpk.mjs'
import { waitForGuest } from '../session.mjs'
import { watchProject } from '../watch.mjs'
import { nextBuild, withPulsePad } from './watch.mjs'

const tag = 'VelaLabSDKInfo '
const probe = `  onInit() {
    device.getInfo({
      success: info => {
        const result = {
          apiLevel: info.APILevel, platform: info.platformVersionCode,
          width: info.screenWidth, height: info.screenHeight,
          shape: info.screenShape, density: info.screenDensity, type: info.deviceType
        }
        console.log('${tag}' + JSON.stringify(result))
        this.value = 'API ' + (info.APILevel || '?')
      },
      fail: (error, code) => console.log('${tag}' + JSON.stringify({ error: code }))
    })
  },`

// Only request documented display and API metadata from the selected
// development runtime. An omitted field stays unknown, with no version guess.
export function buildDeviceProbe(kit, { scratch, exitButton = false } = {}) {
  return withPulsePad(async project => {
    const config = path.join(project, 'src/manifest.json')
    const manifest = JSON.parse(await readFile(config, 'utf8'))
    manifest.package = exitButton ? 'org.velalab.exitprobe' : 'org.velalab.sdkinfo'
    manifest.name = exitButton ? 'ExitProbe' : 'SDKInfo'
    manifest.features.push({ name: 'system.device' })
    if (exitButton) manifest.features.push({ name: 'system.app' })
    await writeFile(config, JSON.stringify(manifest, null, 2))
    const page = path.join(project, 'src/pages/index/index.ux')
    let text = await readFile(page, 'utf8')
    if (exitButton) {
      text = text.replace('import router', "import app from '@system.app'\nimport router")
        .replace('PulsePad', manifest.name)
        .replace('@click="clear">Clear', '@click="quit">Exit')
        .replace('  press(key) {', '  quit() {\n    app.terminate()\n  },\n  press(key) {')
        .replace('    this.count++', "    this.count++\n    console.log('VelaLabPressed', key)")
    }
    await writeFile(page, text.replace('import router', "import device from '@system.device'\nimport router")
      .replace('  press(key) {', probe + '\n  press(key) {'))
    const watch = await watchProject(kit, project, { scratch })
    try {
      const { file } = await nextBuild(watch)
      const { bytes, target } = await readRpk(kit, file)
      if (target !== manifest.package) throw new Error('测试包标识不符')
      return { target, bytes }
    } finally {
      await watch.close()
    }
  }, scratch)
}

export async function readDeviceInfo(session, { after, timeout = 60000, signal }) {
  const { value } = await waitForGuest(session, ({ text }) => text.includes(tag), { after, timeout, signal })
  const body = stripVTControlCharacters(value.text.slice(value.text.indexOf(tag) + tag.length))
  const result = JSON.parse(body)
  if (!result || result.error !== undefined || !result.width || !result.height) {
    throw new Error(`device.getInfo 未返回可验证的结果 ${body}`)
  }
  return result
}
