import { waitForGuest } from '../session.mjs'

export const configPath = '/tmp/quickapp_debug_cfg.json'

const record = /\[\d\d\/\d\d \d\d:\d\d:\d\d\] \[\d+\] \[ap\] /
const address = /\[getMqttAddrFromFile:\d+\] (ide.*)$/
const started = /\[AIOTJS\] \[start:\d+\] (?:ide connector start|mqtt start)/

function terminal({ text }) {
  return address.test(text.trimEnd()) || started.test(text) ||
    (text.includes('getMqttAddrFromFile:') && text.includes(`open ${configPath} failed`))
}

// These Miwear builds read the debugger address once during system
// startup, not when the selected application opens.
export function startupReader(session, { timeout = 180000, signal } = {}) {
  const { entries, cursor, missed } = session.log.read()
  if (missed) throw new Error('Miwear 启动日志已被覆盖，无法确认调试配置读取状态')
  if (entries.some(terminal)) {
    throw new Error('此 Miwear 会话已完成启动时的调试配置读取。请在新会话 ready 后立即准备 Inspector')
  }
  return async config => {
    // Another task can log in the middle of "ide path" or the device
    // name. Match both parts against the exact string we wrote. Accept
    // only the first unstamped stdout line after the interruption.
    const expected = 'ide path ' + config
    let suffix
    const done = line => {
      if (suffix) {
        return terminal(line) || (line.source === 'stdout' && line.text.search(record) !== 0)
      }
      if (!terminal(line)) return false
      const prefix = address.exec(line.text.trimEnd())?.[1]
      if (line.source !== 'stdout' || !prefix) return true
      const end = prefix.search(record)
      if (end < 0 || !expected.startsWith(prefix.slice(0, end))) return true
      suffix = expected.slice(end)
      return !suffix
    }
    const { value } = await waitForGuest(session, done, { after: cursor, timeout, signal })
    const text = value.text.trimEnd()
    const matched = suffix
      ? value.source === 'stdout' && text === suffix
      : address.exec(text)?.[1] === expected
    if (!matched) throw new Error('Miwear 启动时未读取本次调试配置')
  }
}
