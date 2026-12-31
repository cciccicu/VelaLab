import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'

export function captureListings(session, listing) {
  const files = new Map()
  const shell = session.shell?.bind(session)
  const pull = session.pull?.bind(session)
  const empty = { stdout: '', stderr: '' }
  session.shell = async (command, options) => {
    const match = command.match(/^(.+) > (\/data\/velalab-[\da-f-]+\.txt)$/)
    if (match) {
      const [, cmd, file] = match
      assert(!files.has(file))
      files.set(file, await listing(cmd))
      return empty
    }
    if (command.startsWith('rm /data/velalab-')) {
      assert(files.delete(command.slice(3)))
      return empty
    }
    return shell(command, options)
  }
  session.pull = async (source, local, options) => {
    if (!files.has(source)) return pull(source, local, options)
    const value = files.get(source)
    if (value instanceof Error) throw value
    await writeFile(local, value)
  }
  return files
}
