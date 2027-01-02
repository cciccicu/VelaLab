import { useEffect, useRef, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import type { Controller } from './useDevice'
import { useFileDrop } from './useFileDrop'

export const groups = { app: '快应用', face: '表盘', module: '模块' }
export type Kind = keyof typeof groups
const extensions = new Map<string, Kind>([
  ['rpk', 'app'], ['face', 'face'], ['bin', 'face'], ['mwz', 'face'], ['canopus', 'module'],
])
const states = { skipped: '内容一致，已跳过', accepted: '已受理，尚未确认', confirmed: '已确认安装' }
type Installation = {
  status: keyof typeof states
  details: { Canopus?: { reboot_required: boolean | null } }
}
type File = { path: string; kind: Kind }
type Receipt = { kind: Kind; label: string; details?: Installation; target?: string }

export function useInstaller(ctl: Controller) {
  const { token, status, tell, fail } = ctl
  const official = !!ctl.current?.official
  const [pending, setPending] = useState<File>()
  const [busy, setBusy] = useState(false)
  const [percent, setPercent] = useState<number>()
  const [compare, setCompare] = useState(false)
  const [receipt, setReceipt] = useState<Receipt & { revision: number }>()
  const available = !!token && !ctl.busy && !status?.paused && status?.boot?.state === 'ready' && !status.fault
  const enabled = available && !busy && !pending
  const live = useRef(true)
  useEffect(() => {
    live.current = true
    return () => { live.current = false }
  }, [])

  function identify(path: string): File | undefined {
    const ext = /\.([a-z0-9]+)$/i.exec(path)?.[1].toLowerCase()
    const kind = ext && extensions.get(ext)
    if (official && kind !== 'app') fail('官方模拟器仅支持安装 .rpk 快应用')
    else if (!kind) fail('无法识别资源类型，请选择 .rpk、.face、.bin、.mwz 或 .canopus 文件')
    else return { path, kind }
  }

  async function install(file?: File) {
    let progress: Channel<number> | undefined
    setPending(undefined)
    setBusy(true)
    try {
      if (!file) {
        const path = await invoke<string | null>('pick_file', {
          save: false, resources: official ? ['rpk'] : [...extensions.keys()],
        })
        if (!path) return
        file = identify(path)
        if (!file) return
      }
      const { path, kind } = file
      let result: Receipt
      if (official) {
        const { target } = await invoke<{ target: string }>('official_action', { token, request: { action: 'install', arg: path } })
        localStorage.setItem('last-sdk-app/' + ctl.instance, target)
        result = { kind, target, label: '已安装快应用 ' + target }
      } else {
        progress = new Channel<number>()
        setPercent(0)
        progress.onmessage = (n) => setPercent(prev => Math.max(prev ?? 0, n))
        const details = await invoke<Installation>('resource_action', {
          token, request: { op: 'install', kind, path, progress, compare: kind !== 'module' && compare },
        })
        const reboot = details.details.Canopus?.reboot_required ? '，需要重启' : ''
        result = { kind, details, label: groups[kind] + ' · ' + states[details.status] + reboot }
      }
      if (live.current) {
        setReceipt((prev) => ({ ...result, revision: (prev?.revision ?? 0) + 1 }))
        tell(result.label)
      }
    } catch (e) {
      if (live.current) fail(e)
    } finally {
      if (progress) progress.onmessage = () => {}
      setPercent(undefined)
      setBusy(false)
    }
  }

  return {
    enabled, busy, percent, pending, available, compare, setCompare, receipt, fail,
    pick: () => void install(),
    drop: (path: string) => setPending(identify(path)),
    cancel: () => setPending(undefined),
    confirm: () => pending && void install(pending),
  }
}

export type Installer = ReturnType<typeof useInstaller>

export function useResourceDrop(installer: Installer, active = true) {
  return useFileDrop(active && installer.enabled, installer.drop, installer.fail)
}

export function ConfirmDrop({ installer, name }: { installer: Installer; name: string }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => { ref.current!.showModal() }, [])
  const { path, kind } = installer.pending!
  return (
    <dialog ref={ref} className="prefs" onCancel={installer.cancel} aria-label="确认安装">
      <header><h2>安装{groups[kind]}</h2></header>
      <div className="dialog-content">
        <p>将以下文件安装到「{name}」</p>
        <strong style={{ overflowWrap: 'anywhere' }}>{path}</strong>
      </div>
      <footer>
        <div className="spacer" />
        <button onClick={installer.cancel}>取消</button>
        <button className="primary" disabled={!installer.available} onClick={installer.confirm}>确认安装</button>
      </footer>
    </dialog>
  )
}
