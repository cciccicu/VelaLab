import { randomUUID } from 'node:crypto'
import { isDeepStrictEqual, stripVTControlCharacters } from 'node:util'
import { generatedIcon } from './miwear.mjs'
import { profile } from './profile.mjs'
import { pushBytes, readBuildRpk, verifyInstalled } from './rpk.mjs'

const certificate = 'META-INF/CERT'
const metadata = new Set([certificate, 'META-INF/build.txt', 'manifest.json'])

function settings(manifest) {
  const copy = structuredClone(manifest)
  delete copy.packageInfo?.timeStamp
  return copy
}

// The Toolkit signs a complete package and its diff separately. An
// alternate certificate only belongs to a patch for this exact payload.
function checkPatch(full, patch) {
  if (full.target !== patch.target) throw new Error('差异包与完整包包名不一致')
  for (const [key, entry] of patch.files) {
    const item = full.files.get(key)
    if (!item || (key !== certificate && !entry.getData().equals(item.getData()))) {
      throw new Error(`差异文件与完整包不一致 ${key}`)
    }
  }
}

export async function readInstalledBuild(kit, build) {
  const full = await readBuildRpk(kit, build)
  if (!build.diff) return { full }
  const patch = await readBuildRpk(kit, build, { diffFor: full.target })
  checkPatch(full, patch)
  return { full, alternateCertificate: patch.files.get(certificate) }
}

export function changesBetween(previous, current, patch) {
  if (current.target !== previous.target ||
      !isDeepStrictEqual(settings(previous.manifest), settings(current.manifest))) {
    throw new Error('包名或配置已变更，请全量安装')
  }
  for (const key of previous.files.keys()) {
    if (!current.files.has(key)) throw new Error(`差异包无法删除文件 ${key}，请全量安装`)
  }
  checkPatch(current, patch)
  const changes = []
  for (const [key, entry] of current.files) {
    if (previous.files.get(key)?.getData().equals(entry.getData())) continue
    if (!patch.files.has(key)) throw new Error(`差异包缺少文件 ${key}`)
    if (!metadata.has(key)) changes.push(key)
  }
  if (!changes.length) throw new Error('没有可部署的应用文件变更')
  return changes
}

async function shell(session, command) {
  const { stdout, stderr } = await session.shell(command, { timeout: 60000 })
  if (stderr.trim()) throw new Error(`${command} 出错 ${stderr}`)
  return stripVTControlCharacters(stdout).trim()
}

// Read and validate all artifacts before stopping the app or writing to
// the device. The preflight also detects edits made outside this watcher.
async function plan(apps, base, next) {
  const { session } = apps
  const image = profile(session.device.image.id)
  if (!base.root || base.root !== next.root || !base.file || !next.file ||
      !next.diff || next.revision <= base.revision || next.base !== base.revision) {
    throw new Error('请选择同一监听进程中相邻的成功构建及对应的差异包')
  }
  const { full: previous, alternateCertificate } = await readInstalledBuild(session.kit, base)
  const current = await readBuildRpk(session.kit, next)
  const { target } = current
  const patch = await readBuildRpk(session.kit, next, { diffFor: target })
  const changes = changesBetween(previous, current, patch)
  const directory = `${image.appDir}/${target}`
  if ((await apps.info(target))?.path !== directory) throw new Error('安装目录不匹配，请确认当前设备和应用')
  const icon = image.manager === 'xms'
    ? generatedIcon(session, directory, previous, current, changes)
    : undefined
  const before = await verifyInstalled(session, directory, previous, alternateCertificate, icon)
  return {
    target, changes, files: patch.files,
    async apply() {
      const stage = `${image.appDir}/velalab-${randomUUID()}.diff.rpk`
      await pushBytes(session, patch.bytes, stage, { timeout: 60000 })
      const output = await shell(session, `unzip -o ${stage} -d ${directory}`)
      const cleanup = await shell(session, `rm ${stage}`)
      const after = await verifyInstalled(session, directory, current, patch.files.get(certificate), icon)
      if (icon && !after.equals(before)) throw new Error(`Miwear 生成的图标已变化 ${icon}`)
      return { target, revision: next.revision, changes, bytes: patch.bytes.length, output, cleanup }
    }
  }
}

export async function prepareDiff(apps, base, next) {
  if (profile(apps.session.device.image.id).manager === 'vapp') {
    throw new Error('PRE 仅支持在应用完全停止后部署差异包')
  }
  return plan(apps, base, next)
}

// The caller serializes installation, launch and removal for this session.
// Neither a partial plan nor a delayed apply escapes the stopped check.
export async function applyStoppedDiff(apps, base, next) {
  const update = await plan(apps, base, next)
  if (await apps.task(update.target)) throw new Error(`应用任务仍存在 ${update.target}`)
  return update.apply()
}

export async function diffAndReload(apps, base, next, options) {
  const update = await prepareDiff(apps, base, next)
  const stop = await apps.stop(update.target, options)
  let diff
  try {
    diff = await update.apply()
    const start = await apps.start(update.target, options)
    return { stop, diff, start }
  } catch (cause) {
    const error = new Error(diff ? '设备文件已更新，未确认应用启动' : '已确认应用停止，未确认差异部署', { cause })
    error.stop = stop
    if (diff) error.diff = diff
    throw error
  }
}
