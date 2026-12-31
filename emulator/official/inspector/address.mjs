import { mkdtemp, readFile, rm } from 'node:fs/promises'
import path from 'node:path'
import { readListing } from '../nsh.mjs'
import { pushBytes } from '../rpk.mjs'
import { profile } from '../profile.mjs'
import { waitForGuest } from '../session.mjs'

const address = '10.0.2.15:101'
const name = 'debugger_ip.cfg'
const remote = '/data/' + name

async function exists(session) {
  const listing = await readListing(session, 'ls /data')
  if (!listing.startsWith('/data:')) throw new Error('无法确认 4.0 调试配置路径')
  return listing.split(/\s+/).some(item => item === name || item === name + '/')
}

async function verify(session, config) {
  const temporary = await mkdtemp(path.join(session.device.home, '.debug-address-'))
  try {
    const file = path.join(temporary, name)
    await session.pull(remote, file)
    if (!(await readFile(file)).equals(config)) throw new Error('调试配置已变化，保留 ' + remote)
  } finally {
    await rm(temporary, { recursive: true, force: true })
  }
}

// Miwear 4.0 reads the Toolkit's debugger_ip.cfg on app launch. Keep
// the file only during this operation, while holding the app manager
// lock. Never replace an existing file or unlink a changed one.
export async function startWithAddress(session, target, launch, { timeout = 90000, signal } = {}) {
  const image = profile(session.device.image.id)
  if (image.inspector !== 'direct' || image.manager !== 'xms' || !session.status().legacyPort) {
    throw new Error('请选择已启用本机调试转发的 Miwear 4.0 实例')
  }
  signal?.throwIfAborted()
  const config = await readFile(path.join(session.kit.assets, name))
  if (config.toString().trim() !== address) throw new Error('控制模块的调试地址与转发规则不符')
  if (await exists(session)) throw new Error('已有调试配置 ' + remote)
  await pushBytes(session, config, remote, { signal })
  let receipt, failure
  try {
    await verify(session, config)
    const after = session.log.cursor
    receipt = await launch()
    const prefix = `[${receipt.task.pid}] [ap] [AIOTJS]`
    await waitForGuest(session, ({ text }) => text.includes(prefix) &&
      (text.endsWith('wait show_event_sem_ OK') || text.endsWith('App Closed - ' + target)),
    { after, timeout, signal })
    const { entries, missed } = session.log.read(after)
    const read = entries.find(({ text }) => text.includes('init_debugger_ip:') &&
      text.endsWith("Set debugger ip: '" + address))
    const thread = entries.filter(({ text }) => text.includes(prefix))
    const server = thread.find(({ text }) => text.endsWith('start cdp server success.'))
    if (missed || !read || !server ||
        !thread.some(({ text }) => text.endsWith('Launching App - hap://app/' + target + ' ...')) ||
        thread.some(({ text }) => text.endsWith('App Closed - ' + target))) {
      throw new Error('无法确认所选 Miwear 应用及其调试线程')
    }
    receipt.debugger = { after, evidence: server.text, address: read.text }
  } catch (error) {
    failure = error
  }
  try {
    if (await exists(session)) {
      await verify(session, config)
      const { stdout, stderr } = await session.shell('rm ' + remote)
      if (stdout.trim() || stderr.trim() || await exists(session)) throw new Error('未清理调试配置 ' + remote)
    }
  } catch (error) {
    if (!failure) throw error
    throw new AggregateError([failure, error], `${failure.message}。调试配置清理失败 ${remote}`, { cause: failure })
  }
  if (failure) throw failure
  return receipt
}
