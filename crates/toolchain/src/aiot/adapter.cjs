// AIoT Toolkit 2.0.5 internals. These changes live only in the current
// build process. Never edit the installed packages or the user's source.
const fs = require('node:fs')
const path = require('node:path')
const { createRequire } = require('node:module')
const { execFileSync } = require('node:child_process')

function inside(parent, file) {
  const rel = path.relative(parent, file)
  return rel !== '..' && !rel.startsWith('..' + path.sep) && !path.isAbsolute(rel)
}

// FileLane clears UxConfig.output before and after building. Both it and
// the compiler must use our private directory, never ../.temp_<project>.
function useWorkspace(load) {
  const { UxConfig } = load('@aiot-toolkit/aiotpack')
  Object.defineProperty(UxConfig.prototype, 'output', {
    value: path.relative(process.cwd(), path.join(__dirname, 'work'))
  })
}

function useManagedJsc(CommonUtil, toolkit) {
  // The Windows JSC cannot open a non-ASCII absolute argument. Use cwd.
  function compileJsc(cwd) {
    const exe = process.platform === 'win32' ? 'win32_aiotjsc.exe' : process.platform + '_aiotjsc'
    const file = path.join(toolkit, '..', '@aiot-toolkit/jsc/lib/jsc', exe)
    execFileSync(file, ['-ms', '.'], { cwd, stdio: 'inherit', windowsHide: true })
  }
  const original = CommonUtil.requireNodeModule
  CommonUtil.requireNodeModule = async function (root, name) {
    if (name === '@aiot-toolkit/jsc') return { default: compileJsc }
    return original.call(this, root, name)
  }
}

function selectSources(load, src, sourceRoot) {
  // Several pre-compiler calls omit sourceRoot even when webpack has it.
  const files = load('@aiot-toolkit/aiotpack/lib/utils/ux/UxFileUtils').default
  for (const name of ['validateManifest', 'validateSitemap', 'getManifestInfo']) {
    const original = files[name]
    files[name] = (dir, source = sourceRoot) => original.call(files, dir, source)
  }
  const loader = load('@aiot-toolkit/aiotpack/lib/utils/ux/UxLoaderUtils').default
  loader.isAppUx = file => path.resolve(file) === path.join(src, 'app.ux')

  // Only workers and services are hard-coded to ./src/. Page and app
  // requests already contain the correct path, including nested sources.
  const compiler = load('@aiot-toolkit/aiotpack/lib/compiler/javascript/vela/utils/UxCompileUtil').default
  const resolve = compiler.resolveEntries
  const prefix = './' + sourceRoot.replaceAll('\\', '/') + '/'
  compiler.resolveEntries = function (...args) {
    const entries = resolve.apply(this, args)
    for (const [key, request] of Object.entries(entries)) {
      if (request.startsWith('./src/') && (!request.includes('?') || key.startsWith('services/'))) {
        entries[key] = prefix + request.slice('./src/'.length)
      }
    }
    return entries
  }
}

function scopeFiles(FileUtil, root, src, config) {
  // FileLane walks the whole project, including any nested apps.
  // A directory on the way to the selected source must remain traversable.
  const read = FileUtil.readAlldirSync
  FileUtil.readAlldirSync = function (dir, include, exclude) {
    if (inside(root, dir) && !inside(dir, src) &&
        fs.existsSync(path.join(dir, 'app.ux')) && fs.existsSync(path.join(dir, 'manifest.json'))) {
      return []
    }
    return read.call(this, dir, include, exclude)
  }

  if (src !== root) return
  // A flat source tree also contains the Toolkit's own working files.
  // Keep them available to the signer, out of the copied resources.
  const skip = new Set([
    config.signRoot || 'sign', config.outputPath, config.releasePath, 'node_modules',
    '.git', '.gitignore', 'velalab.json', 'package.json', 'package-lock.json', 'quickapp.config.js'
  ].map(name => path.resolve(config.projectPath, name)))
  const copy = FileUtil.copyFiles
  FileUtil.copyFiles = function (from, to, exclude, include) {
    if (from === config.projectPath) exclude = [exclude, file => skip.has(file)]
    return copy.call(this, from, to, exclude, include)
  }
}

function configure(load, root, src, config, managedToolkit) {
  const fromPack = createRequire(load.resolve('@aiot-toolkit/aiotpack'))
  const { CommonUtil, FileUtil, ProjectType } = fromPack('@aiot-toolkit/shared-utils')
  // Rust selected a wearable entry. The default detector rereads src/ and
  // classifies band-only manifests as Android even inside VelaUxBuilder.
  ProjectType.getProjectType = () => ProjectType.VELA_UX
  scopeFiles(FileUtil, root, src, config)
  if (config.sourceRoot !== 'src') selectSources(load, src, config.sourceRoot)
  if (managedToolkit && config.enableJsc === true) useManagedJsc(CommonUtil, managedToolkit)
}

module.exports = { configure, inside, useWorkspace }
