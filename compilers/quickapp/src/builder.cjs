// One Node process per build. The event result stays separate from the
// compiler's stdout and the project's own logs.
const fs = require('node:fs')
const path = require('node:path')
const { createRequire } = require('node:module')
const [toolkit, entry, profile, verbose, managedJsc] = process.argv.slice(2)
const { VelaUxBuilder, CompileMode } = require(toolkit)
const load = createRequire(path.join(toolkit, 'package.json'))
const { Loglevel } = load('@aiot-toolkit/shared-utils')
const adapter = require('./adapter.cjs')

class Builder extends VelaUxBuilder {
  getCompilerOption(root, options) {
    const config = super.getCompilerOption(root, options)
    const src = path.dirname(entry)
    config.sourceRoot = path.relative(root, src) || '.'
    config.mode = options.mode
    adapter.configure(load, root, src, config, managedJsc)
    return config
  }
}

async function build() {
  let rpk
  adapter.useWorkspace(load)
  const builder = new Builder({
    onBuildSuccess({ info }) { rpk = info?.rpk },
    onBuildError(error) { throw error },
    onLog(logs) {
      // In 2.0.5 an invalid quickapp.config.js only emits an error log.
      for (const { level, message, filePath, position } of logs) {
        const failed = level === Loglevel.ERROR || level === Loglevel.THROW
        const text = [].concat(message).map(part => part?.word ?? String(part)).join(' ')
        if (!failed && level !== Loglevel.WARN) {
          if (verbose === 'true') console.info(text)
          continue
        }
        const source = filePath && path.resolve(filePath)
        const file = source?.startsWith(adapter.workspace + path.sep)
          ? path.resolve(path.relative(adapter.workspace, source)) : source
        const line = position?.startLine
        const column = position?.startColumn
        fs.appendFileSync(path.join(__dirname, 'diagnostics.jsonl'),
          JSON.stringify({file, line, column, message: text, error: failed}) + '\n')
        if (failed) {
          const location = file ? [file, line, column].filter(v => v != null).join(':') + ' ' : ''
          throw new Error(location + text)
        }
      }
    }
  })
  try {
    const mode = profile === 'release' ? CompileMode.PRODUCTION : CompileMode.DEVELOPMENT
    // Pass a default before the Toolkit merges quickapp.config.js so projects can opt out.
    await builder.build(process.cwd(), { mode, enableJsc: true })
    if (!rpk) throw new Error('VelaUxBuilder 没有返回本次构建的 RPK 路径')
    fs.writeFileSync(path.join(__dirname, 'rpk'), rpk)
  } finally {
    await builder.dispose()
  }
}

build().catch(error => {
  console.error(error?.message ?? error)
  process.exitCode = 1
})
