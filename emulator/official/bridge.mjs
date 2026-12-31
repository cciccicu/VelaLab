// A management invocation is short lived, except for start. A running worker
// owns one SDK process and survives the UI that opened it.
import { environment, presets, createDevice } from './management.mjs'
import { VvdStore } from './vvd.mjs'
import { openSession } from './operations.mjs'
import { publish } from './ipc.mjs'

const write = body => process.stdout.write(JSON.stringify(body) + '\n')

async function main() {
  let text = ''
  for await (const chunk of process.stdin.setEncoding('utf8')) text += chunk
  const args = JSON.parse(text)
  const env = environment()
  switch (args.action) {
    case 'presets': return presets()
    case 'create': return createDevice(env, args, progress => write({ progress }))
    case 'delete': {
      const store = new VvdStore(null, env.root)
      await store.remove({ name: args.name, id: args.identity })
      return { deleted: true }
    }
    case 'start': {
      const active = await openSession(env.store(), args.name, args)
      let status
      try {
        status = await publish(active)
      } catch (error) {
        await active.session.kill()
        throw error
      }
      // Keep the management reply open across startup. If the process exits
      // before a client connects, the pipe disappears along with its logs.
      if (args.wait !== false) {
        try { await active.ready }
        catch (cause) { throw Object.assign(new Error(cause.message, { cause }), { code: 'boot_failed' }) }
      }
      return status()
    }
    default: throw new Error('未知的官方模拟器管理操作')
  }
}

main().then(result => write({ result }), error => {
  write({ error: error.message, code: error.code === 'boot_failed' ? error.code : undefined })
  process.exitCode = 1
})
