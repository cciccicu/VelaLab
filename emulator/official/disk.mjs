import { open } from 'node:fs/promises'

// On Linux, writing every zero from the SDK's pre-sized data and coredump
// files can allocate hundreds of MiB per VVD even on a sparse filesystem.
export async function copyDisk(source, destination) {
  const input = await open(source, 'r')
  try {
    const { size, mode } = await input.stat()
    const output = await open(destination, 'wx', mode & 0o777)
    try {
      const zero = Buffer.alloc(1024 * 1024)
      const buffer = Buffer.allocUnsafe(zero.length)
      let offset = 0
      while (offset < size) {
        const count = Math.min(buffer.length, size - offset)
        const { bytesRead } = await input.read(buffer, 0, count, offset)
        if (!bytesRead) throw new Error('复制时源镜像被截断')
        if (buffer.compare(zero, 0, bytesRead, 0, bytesRead) !== 0) {
          let written = 0
          while (written < bytesRead) {
            const result = await output.write(buffer, written, bytesRead - written, offset + written)
            if (!result.bytesWritten) throw new Error('设备镜像写入不完整')
            written += result.bytesWritten
          }
        }
        offset += bytesRead
      }
      await output.truncate(size)
    } finally {
      await output.close()
    }
  } finally {
    await input.close()
  }
}
