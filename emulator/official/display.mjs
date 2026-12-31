const pngHeader = Buffer.from('89504e470d0a1a0a0000000d49484452', 'hex')

// Preserve the SDK timestamps and sequence numbers. A blank response (e.g.
// display off) must not become a cached frame or a successful PNG write.
function request({ format = 'PNG', width = 0, height = 0 }) {
  if (!['PNG', 'RGB888', 'RGBA8888'].includes(format)) throw new Error(`不支持的帧格式 ${format}`)
  for (const n of [width, height]) {
    if (!Number.isInteger(n) || n < 0 || n >= 800) throw new RangeError('请求的穿戴设备画面尺寸无效')
  }
  return { format, width, height }
}

function frame({ format: { format, width, height }, image, seq, timestampUs }) {
  const empty = !image.length
  if (!empty) {
    if (format === 'PNG') {
      if (image.length < 24 || !image.subarray(0, 16).equals(pngHeader) ||
          image.readUInt32BE(16) !== width || image.readUInt32BE(20) !== height) {
        throw new Error('官方画面 PNG 头与尺寸不符')
      }
    } else if (image.length !== width * height * (format === 'RGB888' ? 3 : 4)) {
      throw new Error('官方画面像素长度与尺寸不符')
    }
  }
  return { format, width, height, image, seq, timestampUs, empty }
}

export async function screenshot(controller, options = {}) {
  return frame(await controller.call('getScreenshot', request(options), { timeout: options.timeout }))
}

export async function *frames(controller, options = {}) {
  const stream = controller.stream('streamScreenshot', request(options), { signal: options.signal })
  let previous
  for await (const value of stream) {
    const current = frame(value)
    const dropped = previous === undefined ? 0 : Math.max(0, current.seq - previous - 1)
    previous = current.seq
    yield { ...current, dropped }
  }
}
