import { SourceMap } from 'node:module'

// Do not resolve a device-supplied file:// URL on the host, or fetch an
// external map. The development compiler can embed the map in the script.
export function inlineMap(url) {
  const match = url?.match(/^data:application\/json(?:;charset=utf-8)?;base64,([a-z0-9+/=]+)$/i)
  if (!match) return null
  const payload = JSON.parse(Buffer.from(match[1], 'base64').toString('utf8'))
  if (payload.version !== 3 || !Array.isArray(payload.sources)) throw new Error('Source Map 不是 v3 源文件映射')
  return new SourceMap(payload)
}

/** CDP 行列和映射结果均从 0 起。未覆盖的生成代码不借用上一行的映射。 */
export function original(map, { lineNumber, columnNumber = 0 }) {
  if (!map) return null
  if (![lineNumber, columnNumber].every(n => Number.isSafeInteger(n) && n >= 0)) throw new RangeError('行列无效')
  const location = map.findEntry(lineNumber, columnNumber)
  if (location.generatedLine !== lineNumber || location.originalSource == null) return null
  return {
    url: location.originalSource, lineNumber: location.originalLine,
    columnNumber: location.originalColumn, name: location.name
  }
}

/**
 * 使用开发构建的 devtool: 'inline-source-map'。
 * const sources = await observeSources(inspector)
 * const page = await sources.source(sources.scripts().find(x => x.url.endsWith('/index.js')).scriptId)
 * const location = page.original({ lineNumber: 201, columnNumber: 28 })
 */
export async function observeSources(inspector, options) {
  const { lifetime, events } = inspector
  // A direct 4.0 connection already carries the initial scripts and does
  // not repeat them on Debugger.enable. It cannot span app restarts.
  const start = inspector.transport === 'websocket' ? 0 : events.cursor
  await inspector.request('Debugger.enable', {}, options)
  function scripts() {
    lifetime.throwIfAborted()
    const { entries, missed } = events.read(start)
    if (missed) throw new Error('脚本通知已不完整，请重新启用脚本观察')
    const parsed = new Map()
    for (const event of entries) {
      if (event.method === 'Debugger.scriptParsed') parsed.set(event.params.scriptId, event.params)
    }
    return [...parsed.values()]
  }
  return {
    scripts,
    async source(scriptId, requestOptions) {
      const script = scripts().find(s => s.scriptId === scriptId)
      if (!script) throw new Error('此应用尚无该脚本')
      const { scriptSource } = await inspector.request('Debugger.getScriptSource', { scriptId }, requestOptions)
      const mapUrl = script.sourceMapURL || scriptSource.match(/\/\/# sourceMappingURL=(\S+)\s*$/)?.[1]
      const map = inlineMap(mapUrl)
      return {
        script, scriptSource, map,
        original(position) {
          if (position.scriptId != null && position.scriptId !== scriptId) return null
          return original(map, position)
        }
      }
    }
  }
}

// 20261106 can label the only active page script "file://app.js".
// Keep the URL for CDP, but verify the loaded code against the developer's
// exact local build before interpreting it as that page.
export async function readPageSource(sources, url, bytes, options) {
  if (!Buffer.isBuffer(bytes) || !bytes.length) throw new Error('需要开发包中页面脚本的原始字节')
  const scripts = sources.scripts()
  let candidates = scripts.filter(s => s.url === url)
  if (!candidates.length && url.startsWith('file://pages/') &&
      scripts.length === 1 && scripts[0].url === 'file://app.js') {
    candidates = scripts
  }
  if (candidates.length !== 1) throw new Error('当前应用未唯一确定页面脚本 ' + url)
  const page = await sources.source(candidates[0].scriptId, options)
  if (!bytes.equals(Buffer.from(page.scriptSource))) throw new Error('运行中的脚本与开发包不一致 ' + url)
  return page
}
