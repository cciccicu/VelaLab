import WebSocket from 'ws'
import { miwearApps, transition } from '../miwear.mjs'
import { preApps } from '../pre.mjs'
import { packageName } from '../rpk.mjs'
import { profile } from '../profile.mjs'
import { waitForGuest } from '../session.mjs'
import { Inspector } from './protocol.mjs'

const active = new WeakSet()

// Unlike MQTT, direct CDP does not send App.started. Wait for the full
// installed app.js URL on this connection before issuing any requests.
async function connect(session, port, target, directory, { after, exited, timeout, signal, miwear }) {
  const socket = new WebSocket('ws://127.0.0.1:' + port + '/', { handshakeTimeout: timeout })
  const activity = new AbortController()
  const send = message => new Promise((resolve, reject) => {
    socket.send(JSON.stringify(message), error => error ? reject(error) : resolve())
  })
  const shutdown = async () => {
    activity.abort()
    socket.terminate()
    active.delete(session)
  }
  const inspector = new Inspector(target, send, shutdown, session, 'websocket')
  const fail = error => {
    if (activity.signal.aborted) return
    inspector.detached(error)
    void inspector.close()
  }
  const prefix = 'file://' + directory + '/' + target + '/'
  const buffer = []
  let verified = false
  socket.on('open', () => inspector.subscribed())
  socket.on('error', fail)
  socket.on('close', code => fail(new Error(`4.0 调试连接已断开 (${code})`)))
  socket.on('message', bytes => {
    if (activity.signal.aborted) return
    try {
      const message = JSON.parse(bytes.toString('utf8'))
      if (message.method === 'App.started' || message.method === 'App.stopped') {
        throw new Error('4.0 直连通道收到意外的生命周期消息')
      }
      if (message.method === 'Debugger.scriptParsed') {
        const url = message.params?.url
        // Miwear announces the installed script catalog on connection.
        // Never forward names, script IDs or sources from another app.
        if (miwear && typeof url === 'string' && url.startsWith('file://' + directory + '/') &&
            !url.startsWith(prefix)) return
        if (typeof url !== 'string' || !url.startsWith(prefix)) throw new Error('4.0 调试脚本与所选应用不符')
        if (!verified && url === prefix + 'app.js') {
          verified = true
          inspector.started(target)
          for (const event of buffer.splice(0)) inspector.receive(event)
        }
      }
      if (miwear && message.method === 'Page.frameNavigated' &&
          message.params?.frame?.id !== 'hap://' + target) {
        throw new Error('Miwear 调试页面与所选应用不符')
      }
      if (verified) inspector.receive(message)
      else if (buffer.length < 64) buffer.push(message)
      else throw new Error('未收到 4.0 应用入口脚本')
    } catch (error) {
      fail(error)
    }
  })
  waitForGuest(session, exited, { after, signal: activity.signal, timeout: 0x7fffffff })
    .then(() => fail(new Error(miwear ? 'Miwear 被调试应用已离开前台或关闭' : '4.0 被调试应用已关闭')), fail)
  try {
    await inspector.attached({ timeout, signal })
    if (miwear) {
      const cursor = inspector.events.cursor
      await inspector.request('DOM.getDocument', { depth: 0 }, { timeout, signal })
      const lifetime = inspector.lifetime
      await inspector.events.wait(event => event.method === 'Page.frameNavigated', {
        after: cursor, timeout, signal: signal ? AbortSignal.any([signal, lifetime]) : lifetime
      })
    }
    return inspector
  } catch (error) {
    await inspector.close()
    throw error
  }
}

async function start(session, target, miwear, { timeout = 90000, signal } = {}) {
  packageName(target)
  signal?.throwIfAborted()
  if (miwear) {
    const image = profile(session.device.image.id)
    if (image.inspector !== 'direct' || image.manager !== 'xms') throw new Error('请选择 Miwear 4.0 镜像')
  }
  const { legacyPort } = session.status()
  if (!/^\d+$/.test(legacyPort) || Number(legacyPort) < 1024 || Number(legacyPort) > 65535) {
    throw new Error('请在启动时显式启用 4.0 调试端口')
  }
  if (active.has(session)) throw new Error('本会话已有 4.0 Inspector')
  active.add(session)
  try {
    const apps = miwear ? await miwearApps(session, { timeout, signal }) : preApps(session)
    const launch = await apps.start(target, { debug: true, timeout, signal })
    const thread = miwear ? launch.task.pid : launch.task.thread
    const exited = ({ text }) => (text.includes(`[${thread}] [ap] [AIOTJS]`) &&
      text.endsWith('App Closed - ' + target)) ||
      (miwear && ['toBG', 'background', 'closing', 'stopped'].includes(transition(text, target)))
    const inspector = await connect(session, legacyPort, target, apps.directory,
      { after: launch.debugger.after, exited, timeout, signal, miwear })
    return { inspector, launch }
  } catch (error) {
    active.delete(session)
    throw error
  }
}

export function startPreInspector(session, target, options) {
  return start(session, target, false, options)
}

export function startReleaseInspector(session, target, options) {
  return start(session, target, true, options)
}
