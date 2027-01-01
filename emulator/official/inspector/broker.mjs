import { randomBytes } from 'node:crypto'
import { once } from 'node:events'
import { createServer } from 'node:tls'
import aedes from 'aedes'
import selfsigned from 'selfsigned'
import { transition } from '../miwear.mjs'
import { readListing } from '../nsh.mjs'
import { profile } from '../profile.mjs'
import { packageName, pushBytes } from '../rpk.mjs'
import { waitForGuest } from '../session.mjs'
import { Inspector } from './protocol.mjs'
import { configPath, startupReader } from './startup.mjs'

const active = new WeakSet()

function brokerFor(device) {
  const commands = new Set([`devtools/${device}/cdp`, `device/${device}/command`])
  const updates = new Set([`device/${device}/cdp`, `vela-ide/${device}/command`])
  return aedes({
    queueLimit: 80,
    authenticate(client, user, password, done) {
      done(null, client.id === device && this.connectedClients === 0)
    },
    authorizeSubscribe(client, subscription, done) {
      done(null, commands.has(subscription.topic) ? subscription : null)
    },
    authorizePublish(client, packet, done) {
      done(updates.has(packet.topic) && !packet.retain ? null : new Error('不接受该调试消息'))
    }
  })
}

async function serve(session, target, verifyConfig) {
  // As in the official controller, use a local TLS broker. Keep the key
  // in memory, only listen on loopback, and give each run its own topics.
  const device = 'vela_emulator_' + randomBytes(4).toString('hex')
  const pem = selfsigned.generate([{ name: 'commonName', value: 'localhost' }],
    { keySize: 2048, days: 1, algorithm: 'sha256' })
  const broker = brokerFor(device)
  const topic = `devtools/${device}/cdp`
  const server = createServer({ key: pem.private, cert: pem.cert }, broker.handle)
  const sockets = new Set()
  server.on('connection', socket => {
    sockets.add(socket)
    socket.once('close', () => sockets.delete(socket))
  })
  const send = message => new Promise((resolve, reject) => {
    const payload = Buffer.from(JSON.stringify(message))
    broker.publish({ cmd: 'publish', topic, qos: 1, retain: false, dup: false, payload },
      error => error ? reject(error) : resolve())
  })
  let config
  let activity
  const fail = () => {
    inspector.detached(session.guestLifetime.reason)
    inspector.close().catch(error => inspector.detached(error))
  }
  async function shutdown() {
    activity?.abort()
    session.guestLifetime?.removeEventListener('abort', fail)
    try {
      const stopped = new Promise(resolve => server.close(resolve))
      for (const socket of sockets) socket.destroy()
      await Promise.all([stopped, new Promise(resolve => broker.close(resolve))])
      if (config && !session.status().exit && !session.guestLifetime?.aborted) {
        const { stdout } = await session.shell(`cat ${configPath}`)
        if (stdout.trim() === config) await session.shell(`rm ${configPath}`)
      }
    } finally {
      active.delete(session)
    }
  }
  const inspector = new Inspector(target, send, shutdown, session)
  broker.on('subscribe', subscriptions => {
    if (subscriptions.some(item => item.topic === topic)) inspector.subscribed()
  })
  broker.on('publish', (packet, client) => {
    if (!client || client.id !== device) return
    try {
      const message = JSON.parse(packet.payload.toString('utf8'))
      inspector.receive(message)
      if (inspector.lifetime.aborted) activity?.abort()
      if (message.method === 'App.started' && message.data?.packagename === inspector.target) {
        const app = inspector.target
        // The runtime can leave MQTT connected without App.stopped.
        // Observe the specific package's AMS or Miwear exit event too.
        activity?.abort()
        activity = new AbortController()
        const { signal } = activity
        const exited = ({ text }) =>
          (text.includes(`reportActivityStatus called by ${app}/`) && text.endsWith(' [destroyed]')) ||
          transition(text, app) === 'stopped'
        waitForGuest(session, exited, { timeout: 0x7fffffff, signal }).then(() => {
          if (!signal.aborted) inspector.detached(new Error('被调试快应用已销毁'), false)
        }, error => {
          if (!signal.aborted) inspector.detached(error)
        })
      }
    } catch {
      inspector.detached(new Error('设备返回了无效调试消息'))
    }
  })
  broker.on('clientDisconnect', client => {
    if (client.id === device) inspector.detached(new Error('设备已断开调试通道'))
  })
  broker.on('clientError', (client, error) => {
    if (client?.id === device) inspector.detached(error)
  })
  server.on('error', error => inspector.detached(error))
  try {
    server.listen(0, '127.0.0.1')
    await once(server, 'listening')
    config = JSON.stringify({ mqttHost: '10.0.2.2', mqttPort: server.address().port, device })
    await pushBytes(session, Buffer.from(config), configPath)
    await verifyConfig?.(config)
    session.guestLifetime?.throwIfAborted()
    session.guestLifetime?.addEventListener('abort', fail, { once: true })
    session.completed.then(() => inspector.close()).catch(error => {
      inspector.detached(error)
    })
    return inspector
  } catch (error) {
    await inspector.close()
    throw error
  }
}

export async function prepareInspector(session, target, options) {
  packageName(target)
  options?.signal?.throwIfAborted()
  const image = profile(session.device.image.id)
  if (image.inspector !== 'mqtt') {
    throw new Error('此镜像尚未验证 MQTT Inspector')
  }
  if (active.has(session)) throw new Error('本会话已有 Inspector')
  active.add(session)
  try {
    const verifyConfig = image.manager === 'xms' ? startupReader(session, options) : undefined
    const listing = await readListing(session, 'ls /tmp', options)
    if (!listing.startsWith('/tmp:') || /(?:^|\s)quickapp_debug_cfg\.json(?:$|\s|\/)/.test(listing)) {
      throw new Error(`无法确认调试配置路径为空 ${configPath}`)
    }
    return await serve(session, target, verifyConfig)
  } catch (error) {
    active.delete(session)
    throw error
  }
}
