// One Node process per build. The event result stays separate from the
// compiler's stdout and the project's own logs.
const fs = require('node:fs')
const path = require('node:path')
const { createRequire } = require('node:module')
const [toolkit, entry, profile, managedJsc] = process.argv.slice(2)
const { VelaUxBuilder, CompileMode } = require(toolkit)
const load = createRequire(path.join(toolkit, 'package.json'))
const { Loglevel } = load('@aiot-toolkit/shared-utils')
const adapter = require('./adapter.cjs')

// AIoT cleans and replaces BOTH output directories. They must be distinct
// subtrees of this project, separate from source and signing directories.
function checkOutputs(root, src, config) {
  const outputs = [config.outputPath, config.releasePath].map(dir => path.resolve(root, dir))
  const inputs = [path.resolve(root, config.signRoot || 'sign')]
  if (src !== root) inputs.push(src)
  for (const dir of outputs) {
    if (dir === root || !adapter.inside(root, dir) ||
        inputs.some(input => adapter.inside(dir, input) || adapter.inside(input, dir)) ||
        adapter.hasApp(dir)) {
      throw new Error('构建器将清空目录，请指定工程内独立的产物目录：' + dir)
    }
    // Flat projects have no separate src/ boundary. Only reuse a nonempty
    // custom output if it already holds the corresponding compiler output.
    if (src === root && dir !== path.join(root, 'build') && dir !== path.join(root, 'dist') &&
        fs.existsSync(dir)) {
      const files = fs.readdirSync(dir)
      const generated = dir === outputs[0]
        ? files.includes('manifest.json') && (files.includes('app.js') || files.includes('app.jsc'))
        : files.every(file => /\.rpk$/i.test(file))
      if (files.length && !generated) throw new Error('平铺工程的自定义输出会覆盖已有文件：' + dir)
    }
  }
  if (adapter.inside(outputs[0], outputs[1]) || adapter.inside(outputs[1], outputs[0])) {
    throw new Error('outputPath 和 releasePath 不能相同或互相包含')
  }
}

class Builder extends VelaUxBuilder {
  getCompilerOption(root, options) {
    const config = super.getCompilerOption(root, options)
    const src = path.dirname(entry)
    config.sourceRoot = path.relative(root, src) || '.'
    config.mode = options.mode
    checkOutputs(root, src, config)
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
      for (const { level, message } of logs) {
        if (level === Loglevel.ERROR || level === Loglevel.THROW) {
          throw new Error([].concat(message).map(part => part?.word ?? part).join(' '))
        }
      }
    }
  })
  try {
    const mode = profile === 'release' ? CompileMode.PRODUCTION : CompileMode.DEVELOPMENT
    await builder.build(process.cwd(), { mode })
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
