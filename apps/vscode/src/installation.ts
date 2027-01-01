import { execFile } from 'node:child_process'
import { existsSync, realpathSync } from 'node:fs'
import * as path from 'node:path'
import { promisify } from 'node:util'

const suffix = process.platform === 'win32' ? '.exe' : ''
export const backend = (root: string) => path.join(root, 'libexec', 'velalab-vscode' + suffix)

async function registeredRoots(): Promise<string[]> {
  if (process.platform !== 'win32') return []
  // Use Unicode output even when the system console code page differs from the install path.
  const shell = path.join(process.env.SystemRoot!, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe')
  const script = String.raw`[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\VelaLab')
    if ($key) {
      [Console]::WriteLine($key.GetValue('InstallRoot', ''))
      [Console]::WriteLine($key.GetValue('DevelopmentRoot', ''))
    }`
  const { stdout } = await promisify(execFile)(shell, ['-NoProfile', '-NonInteractive', '-Command', script], {
    windowsHide: true,
  })
  return stdout.split(/\r?\n/)
}

export async function locate(configured?: string): Promise<string | undefined> {
  const valid = (dir?: string): dir is string => !!dir && path.isAbsolute(dir) && existsSync(backend(dir))
  if (configured) return valid(configured) ? configured : undefined
  const [installed, development] = await registeredRoots()
  if (valid(installed)) return installed
  for (const dir of process.env.PATH?.split(path.delimiter) ?? []) {
    if (!path.isAbsolute(dir)) continue
    const candidate = path.join(dir, 'velalab' + suffix)
    if (!existsSync(candidate)) continue
    let root = path.dirname(dir)
    try {
      root = path.dirname(path.dirname(realpathSync(candidate)))
    } catch {
      // Fall back to the directory directly on PATH if symlink resolution fails.
    }
    if (valid(root)) return root
  }
  return valid(development) ? development : undefined
}
