// One local pipe per VVD. A boot token is checked independently of the
// persistent device identifier. Session streams never migrate across boots.
import { createServer } from 'node:net'
import { randomUUID } from 'node:crypto'
import { once } from 'node:events'
import { createInterface } from 'node:readline'
import { frames } from './display.mjs'

async function streamFrames(socket, active, format, send) {
  const abort = new AbortController()
  socket.once('close', () => abort.abort())
  for await (const frame of frames(active.controller(), { format, signal: abort.signal })) {
    if (frame.empty) continue
    if (!send({ image: frame.image.toString('base64') })) {
      await once(socket, 'drain', { signal: abort.signal })
    }
  }
}

async function terminal(socket, lines, session, send) {
  const child = session.terminal()
  const emit = bytes => send({ data: bytes.toString('base64') })
  child.stdout.on('data', emit)
  child.stderr.on('data', emit)
  child.once('error', e => socket.destroy(e))
  child.once('close', () => socket.end())
  try {
    for await (const line of lines) child.stdin.write(JSON.parse(line).data)
  } finally {
    child.stdin.end()
    if (child.exitCode == null) child.kill()
  }
}

async function touchStream(lines, active, send) {
  const controls = await active.pointer()
  let point
  try {
    for await (const line of lines) {
      const event = JSON.parse(line)
      if (event.kind === 'up') {
        if (point) await controls.touch(point, false)
        point = undefined
      } else if (event.kind === 'down' || (event.kind === 'move' && point)) {
        const [x, y] = event.xy
        await controls.touch({ x, y }, true)
        point = { x, y }
      }
      send(null)
    }
  } finally {
    if (point) await controls.touch(point, false)
  }
}

export async function publish(active) {
  const { session } = active
  const token = randomUUID()
  const channel = 'velalab-official-' + session.device.id
  const address = process.platform === 'win32' ? '\\\\.\\pipe\\' + channel : '/tmp/' + channel + '.sock'
  let boot = 'starting', fault
  const status = () => ({
    ...active.state(), session: token, pid: session.status().pid, boot,
    fault: session.status().guestFailure ?? fault,
  })
  const server = createServer(socket => {
    socket.on('error', () => socket.destroy())
    const send = result => socket.write(JSON.stringify({ result }) + '\n')
    const input = createInterface({ input: socket, crlfDelay: Infinity })[Symbol.asyncIterator]()
    async function handle() {
      const first = await input.next()
      if (first.done) return
      const request = JSON.parse(first.value)
      const { action, arg } = request
      if (action === 'status') return send(status())
      if (request.session !== token) {
        socket.write(JSON.stringify({ code: 'session_changed', error: '官方设备运行会话已变化，请重新连接' }) + '\n')
        return
      }
      switch (action) {
        case 'frames': return streamFrames(socket, active, arg, send)
        case 'terminal': return terminal(socket, input, session, send)
        case 'touch': return touchStream(input, active, send)
        default: return send((await active.execute(action, arg)) ?? null)
      }
    }
    handle().catch(error => {
      if (!socket.destroyed) socket.write(JSON.stringify({ error: error.message }) + '\n')
    }).finally(() => socket.end())
  })
  server.listen(address)
  await once(server, 'listening')
  session.completed.then(() => server.close())
  active.ready = session.ready()
  active.ready.then(() => { boot = 'ready' }, error => { boot = 'failed'; fault = error.message })
  return status
}
