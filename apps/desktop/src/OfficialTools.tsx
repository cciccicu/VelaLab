import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useResourceDrop, type Installer } from './Installer'
import type { Tab } from './dockLayout'
import type { Controller } from './useDevice'

type Node = { id: number; parent?: number; name: string; value?: string; attributes: [string, string][] }

function Components({ rows }: { rows: Node[] }) {
  const children = new Map<number, Node[]>()
  const ids = new Set(rows.map((row) => row.id))
  for (const row of rows) {
    const parent = row.parent != null && ids.has(row.parent) ? row.parent : -1
    const bucket = children.get(parent) ?? []
    bucket.push(row)
    children.set(parent, bucket)
  }
  function render(parent: number, depth: number) {
    return children.get(parent)?.map((row) => (
      <details key={row.id} open={depth < 2} style={{ marginLeft: depth ? 14 : 0 }}>
        <summary>{row.name} {row.value} <small>#{row.id}</small></summary>
        {row.attributes.map(([name, value]) => <div key={name} className="sdk-attribute">{name} = {value}</div>)}
        {render(row.id, depth + 1)}
      </details>
    ))
  }
  return <div className="sdk-tree">{render(-1, 0)}</div>
}

export function OfficialTools({ ctl, tab, active, installer }: {
  ctl: Controller
  tab: Tab
  active: boolean
  installer: Installer
}) {
  const [target, setTarget] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [report, setReport] = useState('')
  const [tree, setTree] = useState<Node[]>([])
  const inspecting = ctl.status?.inspecting
  const drop = useResourceDrop(installer, active && tab === 'resources' && !busy)
  const selectedKey = 'last-sdk-app/' + ctl.instance
  const call = <T,>(action: string, arg?: string) => invoke<T>('official_action', { token: ctl.token, request: { action, arg } })
  useEffect(() => {
    if (active && !(tab === 'inspect' && inspecting)) setTarget(localStorage.getItem(selectedKey) || '')
  }, [active, selectedKey, installer.receipt])
  useEffect(() => {
    if (tab !== 'resources') return
    setError('')
    setReport('')
  }, [installer.receipt])
  async function execute(action: string) {
    setError('')
    setBusy(true)
    setReport('')
    try {
      if (action === 'tree') {
        setTree(await call<Node[]>('tree'))
        return
      }
      if (action === 'heap') {
        const { usedSize, totalSize } = await call<{ usedSize: number; totalSize?: number }>('heap')
        const size = (bytes: number) => (bytes / 1048576).toFixed(2) + ' MiB'
        setReport('堆已用 ' + size(usedSize) + (totalSize == null ? '' : '，共 ' + size(totalSize)))
        return
      }
      if (action === 'detach') {
        await call('detach')
        setTree([])
        setReport('已断开调试')
        return
      }
      const app = target.trim()
      const result = await call<{ changed?: boolean; status?: string }>(action, app)
      if (action === 'app_stop') {
        setReport(result.status === 'wrapper-remains' ? '脚本已退出，应用界面任务仍在运行'
          : result.changed === false ? '应用未运行' : '已停止 ' + app)
        return
      }
      localStorage.setItem(selectedKey, app)
      if (action === 'inspect') {
        setReport('已连接调试 · ' + app)
        setTree(await call<Node[]>('tree'))
      } else {
        setReport(result.changed === false ? '应用已在前台' : '已启动 ' + app)
      }
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  if (tab === 'diagnostics') return <div className="sdk-tools">
    <h3>{ctl.current?.model_name}</h3>
    <p>镜像版本 {ctl.current?.version} · {ctl.model?.screen.join(' × ')}</p>
    <p>{ctl.status?.fault || (ctl.status?.paused ? '已暂停' : ctl.running ? '运行中' : '已关机')}</p>
    {ctl.running && <p>{inspecting ? '已建立 Inspector 调试会话' : '未开启 Inspector'}</p>}
  </div>
  const button = (action: string, label: string, disabled = false) =>
    <button type="button" disabled={busy || installer.busy || disabled} onClick={() => void execute(action)}>{label}</button>
  return <section className="sdk-tools" {...drop} data-drop="松开以安装快应用">
    {tab === 'resources' && (
      <div className="maintenance-actions">
        <button disabled={!installer.enabled || busy} onClick={installer.pick}>
          {installer.busy ? '正在安装…' : '安装快应用…'}
        </button>
      </div>
    )}
    {(tab === 'resources' || !inspecting) && <input disabled={busy || installer.busy} aria-label="应用包名" placeholder="已安装的快应用包名" value={target} onChange={(e) => {
      setTarget(e.target.value)
      setReport('')
      setError('')
    }} />}
    <div className="maintenance-actions">
      {tab === 'resources' ? <>
        {button('run', '启动', !target.trim())}
        {ctl.status?.canStopApp && button('app_stop', '停止应用', !target.trim())}
      </> : inspecting ? <>
        {button('tree', '刷新组件树')}
        {button('heap', '堆用量')}
        {button('detach', '断开调试')}
      </> : button('inspect', '调试启动', !target.trim())}
    </div>
    {busy && <p role="status">正在等待官方模拟器响应…</p>}
    {error && <p className="error-line">{error}</p>}
    {report && <p role="status">{report}</p>}
    {tab === 'inspect' && !inspecting && !busy && <p>用 Inspector 启动已安装的调试包，查看运行时组件树。</p>}
    {tab === 'inspect' && inspecting && <Components rows={tree} />}
  </section>
}
