import * as vscode from 'vscode'
import type { Session } from './api'
import { message } from './client'
import { choose } from './ui'
import type { Workbench } from './workbench'
import { fields, editSignal, names, summary, type Reading, type Signal, type Value } from './hardware/inputs'
import { audioItems, audioCommand, type Audio, type AudioInput, type AudioRow } from './hardware/audio'

type Optical = { enabled: boolean; rate: number; count: number }
type Snapshot = { readings: Reading[]; optical?: Optical; audio?: Audio; issues: string[] }

export type HardwareMethods = {
  'device/hardware/read': [Session, Snapshot]
  'device/hardware/set': [Session & { input: { type: string; value: Value | null } }, null]
  'device/hardware/optical': [Session & { signal: Signal | null }, null]
  'device/hardware/audio': [Session & { input: AudioInput }, null]
  'device/hardware/time': [Session & { time: string }, string]
}

const groups: [string, string, string[]][] = [
  ['电池与供电', 'plug', ['battery_level', 'battery', 'power']],
  ['定位与环境', 'globe', ['gnss', 'light', 'barometer', 'temperature']],
  ['运动传感器', 'pulse', ['acceleration', 'gyroscope', 'magnetic', 'motion']],
]

type Item = {
  id: string
  label: string
  icon?: string
  description?: string
  tooltip?: string
  children?: Item[]
  ref: Session
  reading?: Reading
  audio?: AudioRow
  canReset?: boolean
}

function treeItem(item: Item) {
  const node = new vscode.TreeItem(
    item.label,
    item.children ? vscode.TreeItemCollapsibleState.Expanded : vscode.TreeItemCollapsibleState.None,
  )
  node.id = item.id
  node.description = item.description
  node.tooltip = item.tooltip
  if (item.icon) node.iconPath = new vscode.ThemeIcon(item.icon)
  if (!item.children) {
    node.contextValue = item.canReset ? 'hardwareReset' : 'hardwareInput'
    node.command = { command: 'velalab.hardware.edit', title: '设置硬件输入', arguments: [item] }
  }
  return node
}

function buildTree(ref: Session, data: Snapshot, originals: Map<string, Value>) {
  const roots: Item[] = []
  for (const [label, icon, kinds] of groups) {
    const children: Item[] = []
    for (const type of kinds) {
      const reading = data.readings.find((r) => r.type === type)
      if (!reading) continue
      const description = summary(reading)
      const details = [names[type] + ' · ' + description]
      if (reading.samples != null) details.push('硬件采样次数 ' + reading.samples)
      if (type === 'battery_level') details.push('固件显示的电量取决于采样周期和设备算法。')
      if (type === 'gnss') details.push('设备只回报信号状态。停止模拟会撤去定位信号。')
      if (originals.has(type)) details.push('停止模拟可恢复到本次编辑前的输入。')
      const canReset = type === 'gnss' ? (reading.value as { signal: boolean }).signal : originals.has(type)
      children.push({
        id: type,
        label: names[type],
        ref,
        description,
        tooltip: details.join('\n'),
        reading,
        canReset,
      })
    }
    if (children.length) roots.push({ id: label, label, icon, ref, children })
  }
  const o = data.optical
  if (o)
    roots.push({
      id: 'optical',
      label: '光学采样',
      icon: 'pulse',
      ref,
      description: o.count ? `${o.rate} Hz · ${o.count} 个样本` : '未循环输入',
      tooltip: (o.enabled ? '固件已开启采样。' : '固件尚未开启采样。') + '停止循环会保留已入队的样本。',
      canReset: o.count > 0,
    })
  if (data.audio)
    roots.push({
      id: 'audio',
      label: '音频',
      icon: 'unmute',
      ref,
      children: audioItems(data.audio).map((audio) => ({ ...audio, ref, audio })),
    })
  roots.push({ id: 'time', label: '设备校时', description: '同步或指定时间…', icon: 'watch', ref })
  return roots
}

export function registerHardware(w: Workbench) {
  let items: Item[] = []
  const changed = new vscode.EventEmitter<void>()
  const view = vscode.window.createTreeView<Item>('velalab.hardware', {
    treeDataProvider: {
      getChildren: (item) => (item ? item.children : items),
      getTreeItem: treeItem,
      onDidChangeTreeData: changed.event,
    },
  })
  const originals = new Map<string, Value>()
  let bound: string | undefined
  let revision = 0
  let timer: NodeJS.Timeout | undefined

  function isCurrent(ref: Session) {
    const current = w.current?.ref
    return current?.id === ref.id && current.session === ref.session
  }

  async function refresh() {
    clearTimeout(timer)
    const request = ++revision
    if (!view.visible) return
    if (w.current?.state.official) {
      items = []
      view.message = '硬件模拟仅适用于真机固件模拟器。'
      changed.fire()
      return
    }
    const ref = w.current?.ref
    if (!ref) {
      items = []
      view.message =
        w.error ||
        w.current?.state.fault ||
        (!w.device
          ? '请选择设备。'
          : !w.current || w.current.state.running
            ? '正在连接设备…'
            : '设备未运行，请先开机。')
      changed.fire()
      return
    }
    try {
      const data = await w.client.call('device/hardware/read', ref)
      if (request !== revision || !isCurrent(ref)) return
      items = buildTree(ref, data, originals)
      view.message = data.issues.join('\n') || undefined
      changed.fire()
      timer = setTimeout(refresh, 2000)
    } catch (e) {
      if (request !== revision || !isCurrent(ref)) return
      items = []
      view.message = '读取硬件失败 · ' + message(e)
      changed.fire()
    }
  }

  function bind() {
    const next = [
      w.device?.id,
      w.current?.ref?.session,
      w.current?.state.generation,
      w.current?.state.running,
      w.error,
    ].join('/')
    if (next === bound) return
    bound = next
    originals.clear()
    items = []
    changed.fire()
    void refresh()
  }

  async function change(item: Item, reset: boolean, input?: Value) {
    const { ref, reading } = item
    const check = () => {
      if (!isCurrent(ref)) throw new Error('目标设备已改变，请重新选择硬件输入。')
    }
    check()
    if (item.id === 'time') {
      const input = await choose(
        vscode.window.showInputBox({
          title: '通过蓝牙伴侣校时',
          prompt: '留空同步电脑时间，或输入本地时间。沿用设备时制。',
          placeHolder: '例如 09:30 或 2026-12-01 09:30:00',
        }),
      )
      check()
      const time = input.trim() || new Date().toISOString()
      const sent = await w.client.call('device/hardware/time', { ...ref, time })
      vscode.window.setStatusBarMessage('校时请求已入队 · ' + sent, 4000)
      return
    }
    if (item.audio) {
      const input = await audioCommand(item.audio, reset)
      check()
      await w.client.call('device/hardware/audio', { ...ref, input })
      if (input.action === 'export') vscode.window.setStatusBarMessage('已导出音频 · ' + input.path, 4000)
      if (input.action === 'feed') vscode.window.setStatusBarMessage('麦克风输入已入队', 3000)
    } else if (item.id === 'optical') {
      const signal = reset ? null : await editSignal()
      check()
      await w.client.call('device/hardware/optical', { ...ref, signal })
    } else if (reading) {
      const type = reading.type
      if (!reset && input === undefined) {
        await vscode.commands.executeCommand('velalab.editInput', type)
        return
      }
      const value = reset ? (type === 'gnss' ? null : originals.get(type)) : input
      if (value === undefined) return
      check()
      await w.client.call('device/hardware/set', { ...ref, input: { type, value } })
      if (!isCurrent(ref)) return
      if (reset) originals.delete(type)
      else if (type !== 'gnss' && !originals.has(type)) originals.set(type, reading.value)
    }
    if (isCurrent(ref)) await refresh()
  }

  w.register('hardware.refresh', refresh)
  w.register('hardware.edit', (item?: Item) => item && change(item, false))
  w.register('hardware.clear', (item?: Item) => item?.canReset && change(item, true))
  w.context.subscriptions.push(
    changed,
    view,
    w.onChange(bind),
    view.onDidChangeVisibility(() => void refresh()),
    {
      dispose() {
        clearTimeout(timer)
        ++revision
      },
    },
  )
  bind()
  return async (ref: Session, type?: string, value?: Value, reset = false) => {
    async function read() {
      const data = await w.client.call('device/hardware/read', ref)
      if (!isCurrent(ref)) throw new vscode.CancellationError()
      return data.readings
    }
    let rows = await read()
    if (type && (reset || value !== undefined)) {
      const reading = rows.find((r) => r.type === type)
      if (!reading) throw new Error('该设备没有对应的硬件输入')
      await change({ ref, reading, id: type, label: names[type] }, reset, value)
      rows = await read()
    }
    return rows.map((row) => ({
      type: row.type,
      label: names[row.type],
      fields: fields(row),
      value: row.value,
      summary: summary(row),
      reset: row.type === 'gnss' || originals.has(row.type),
      kind: row.input.kind,
    }))
  }
}
