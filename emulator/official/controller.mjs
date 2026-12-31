// Reuse the selected controller's proto, credentials and local endpoint.
// The high-level helper logs some send errors without reporting them to
// callers. Await the actual SDK acknowledgement on the same gRPC client.
export class Controller {
  #connection

  constructor(session) {
    this.#connection = session.controller()
    session.completed.then(() => this.close())
  }

  close() {
    this.#connection?.close()
    this.#connection = undefined
  }

  #current() {
    if (!this.#connection) throw new Error('官方模拟器 gRPC 通道已关闭')
    return this.#connection
  }

  call(method, message = {}, { timeout = 10000 } = {}) {
    return new Promise((resolve, reject) => {
      const { client, authMate } = this.#current()
      client[method](message, authMate, { deadline: Date.now() + timeout }, (error, result) => {
        if (error) reject(error)
        else resolve(result)
      })
    })
  }

  async *stream(method, message, { signal } = {}) {
    signal?.throwIfAborted()
    const { client, authMate } = this.#current()
    const call = client[method](message, authMate)
    const cancel = () => call.cancel()
    signal?.addEventListener('abort', cancel, { once: true })
    try {
      for await (const value of call) yield value
    } catch (error) {
      signal?.throwIfAborted()
      throw error
    } finally {
      signal?.removeEventListener('abort', cancel)
      cancel()
    }
  }

  async status() {
    const { version, booted, hardwareConfig } = await this.call('getStatus')
    const fields = Object.fromEntries(hardwareConfig.entry.map(item => [item.key, item.value]))
    const screen = {
      width: Number(fields['hw.lcd.width']), height: Number(fields['hw.lcd.height']),
      density: Number(fields['hw.lcd.density']), shape: fields['hw.lcd.shape'],
      flavor: fields['hw.device.flavor']
    }
    return { version, booted, screen }
  }

  async state() {
    return (await this.call('getVmState')).state
  }

  async setPaused(paused) {
    if (typeof paused !== 'boolean') throw new TypeError('暂停状态必须是布尔值')
    const requested = paused ? 'PAUSED' : 'RUNNING'
    await this.call('setVmState', { state: requested })
    return { requested, observed: await this.state() }
  }
}
