import * as vscode from 'vscode'
import type { Client } from './client'

const VERSION_URL = 'https://velalab.ccicc.icu/version.json'
const CACHE_KEY = 'velalab.updateCheck.cache'
const IGNORED_KEY = 'velalab.updateCheck.ignored'
const CACHE_TTL_MS = 24 * 60 * 60 * 1000
const TIMEOUT_MS = 5000

let warnedMismatch = ''

interface Manifest {
  version: string
  vsix?: string
  tag?: string
  download: string
  release: string
}

interface CacheEntry {
  checkedAt: number
  manifest: Manifest
}

function parseSemver(raw: string): [number, number, number] | null {
  const core = raw.trim().replace(/^[vV]/, '').split(/[-+]/)[0]
  const parts = core.split('.')
  if (parts.length !== 3) return null
  const nums = parts.map((n) => Number.parseInt(n, 10))
  if (nums.some((n) => !Number.isFinite(n) || n < 0)) return null
  return [nums[0], nums[1], nums[2]]
}

function isNewer(latest: string, current: string): boolean {
  const l = parseSemver(latest)
  const c = parseSemver(current)
  if (!l || !c) return false
  for (let i = 0; i < 3; i++) {
    if (l[i] !== c[i]) return l[i] > c[i]
  }
  return false
}

function disabledByEnv(): boolean {
  const raw = (process.env.VELALAB_NO_UPDATE_CHECK ?? '').trim().toLowerCase()
  return raw === '1' || raw === 'true' || raw === 'yes'
}

async function fetchManifest(context: vscode.ExtensionContext, force: boolean): Promise<Manifest | null> {
  const now = Date.now()
  if (!force) {
    if (disabledByEnv()) return null
    const cached = context.globalState.get<CacheEntry>(CACHE_KEY)
    if (cached && now - cached.checkedAt < CACHE_TTL_MS) {
      return cached.manifest
    }
  }
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), TIMEOUT_MS)
  try {
    const res = await fetch(VERSION_URL, {
      signal: controller.signal,
      headers: { 'User-Agent': 'VelaLab-VSCode' },
    })
    if (!res.ok) throw new Error(`HTTP ${res.status}`)
    const manifest = (await res.json()) as Manifest
    await context.globalState.update(CACHE_KEY, { checkedAt: now, manifest })
    return manifest
  } finally {
    clearTimeout(timer)
  }
}

export async function verifyCoreVersion(
  context: vscode.ExtensionContext,
  client: Client,
): Promise<string | undefined> {
  const extVersion = String(context.extension.packageJSON?.version ?? '')
  let coreVersion: string | undefined
  try {
    const res = await client.call('host/version', {})
    coreVersion = res.version
  } catch {
    coreVersion = undefined
  }
  if (!extVersion) return coreVersion
  const mismatchKey = `${coreVersion ?? 'legacy'}->${extVersion}`
  if (coreVersion === extVersion) {
    warnedMismatch = ''
    return coreVersion
  }
  if (warnedMismatch === mismatchKey) return coreVersion
  warnedMismatch = mismatchKey
  const shownCore = coreVersion ?? '旧版本（早于 0.4.3）'
  const choice = await vscode.window.showWarningMessage(
    `VelaLab 核心版本（${shownCore}）与 VS Code 扩展版本（${extVersion}）不匹配，可能出现接口不兼容或功能异常，请升级到相同版本。`,
    '前往下载',
  )
  if (choice === '前往下载') {
    await vscode.env.openExternal(vscode.Uri.parse('https://velalab.ccicc.icu/#download'))
  }
  return coreVersion
}

export async function checkForUpdates(
  context: vscode.ExtensionContext,
  force: boolean,
  coreVersion?: string,
): Promise<void> {
  const extVersion: string = String(context.extension.packageJSON?.version ?? '')
  let manifest: Manifest | null
  try {
    manifest = await fetchManifest(context, force)
  } catch (err) {
    if (force) {
      void vscode.window.showWarningMessage(`检查 VelaLab 更新失败：${err instanceof Error ? err.message : String(err)}`)
    }
    return
  }
  if (!manifest) return

  const targetVsix = manifest.vsix || manifest.version
  const vsixNewer = Boolean(targetVsix && extVersion && isNewer(targetVsix, extVersion))
  const coreNewer = Boolean(manifest.version && coreVersion && isNewer(manifest.version, coreVersion))
  const latestKey = `${manifest.version}/${targetVsix}`

  if (!vsixNewer && !coreNewer) {
    if (force) {
      const detail = coreVersion ? `核心 ${coreVersion} · 扩展 ${extVersion}` : `扩展 ${extVersion}`
      void vscode.window.showInformationMessage(`VelaLab 当前已是最新版本（${detail}）。`)
    }
    return
  }

  if (!force && context.globalState.get<string>(IGNORED_KEY) === latestKey) {
    return
  }

  const parts = []
  if (coreNewer) parts.push(`核心 ${coreVersion} → ${manifest.version}`)
  if (vsixNewer) parts.push(`扩展 ${extVersion} → ${targetVsix}`)
  const summary = `发现新版 VelaLab ${manifest.version}（${parts.join('，')}）。`
  const choice = await vscode.window.showInformationMessage(summary, '前往下载', '查看更新说明', '忽略此版本')
  if (choice === '前往下载') {
    await vscode.env.openExternal(vscode.Uri.parse(manifest.download || 'https://velalab.ccicc.icu/#download'))
  } else if (choice === '查看更新说明') {
    await vscode.env.openExternal(vscode.Uri.parse(manifest.release || 'https://github.com/cciccicu/VelaLab/releases/latest'))
  } else if (choice === '忽略此版本') {
    await context.globalState.update(IGNORED_KEY, latestKey)
  }
}
