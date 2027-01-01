import * as vscode from 'vscode'
import type { Client } from './client'
import type { CreateDevice, Device, Session, State } from './api'
import { choose } from './ui'

type Image = { id: string; version: string; recommended: string; fixed: boolean; experimental: boolean }
export type OfficialPresets = { images: Image[]; runtimes: string[]; dpi: number[] }
export type Component = { id: number; parent?: number; name: string; value?: string; attributes: [string, string][] }

async function number(title: string, value: number, min: number, max: number) {
  return Number(await choose(vscode.window.showInputBox({
    title, value: String(value),
    validateInput: (v) => /^\d+$/.test(v) && +v >= min && +v <= max ? undefined : `请输入 ${min} 到 ${max} 之间的整数`,
  })))
}

export async function configureOfficial(client: Client): Promise<Omit<CreateDevice, 'id'>> {
  const p = await client.call('device/officialPresets', {})
  const { image, label } = await choose(vscode.window.showQuickPick(p.images.map(image => ({
    label: image.id + '@' + image.version, image,
    description: [image.experimental && '实验性', image.fixed && '固定 466 × 466 圆屏', '运行时 ' + image.recommended].filter(Boolean).join(' · '),
  })), { title: '官方模拟器 · 系统镜像（不支持 Canopus）' }))
  const screen: Record<string, number | string> = {}
  if (!image.fixed) {
    const { shape, flavor } = await choose(vscode.window.showQuickPick([
      { label: '圆屏手表', shape: 'circle', flavor: 'watch' },
      { label: '矩形手表', shape: 'rect', flavor: 'watch' },
      { label: '胶囊屏手环', shape: 'pill-shaped', flavor: 'band' },
      { label: '矩形手环', shape: 'rect', flavor: 'band' },
      { label: '圆屏手环', shape: 'circle', flavor: 'band' },
      { label: '胶囊屏手表', shape: 'pill-shaped', flavor: 'watch' },
    ], { title: '屏幕与设备类型' }))
    const width = await number(shape === 'circle' ? '直径（像素）' : '宽度（像素）', shape === 'pill-shaped' ? 212 : 466, 101, 799)
    const height = shape === 'circle' ? width : await number('高度（像素）', shape === 'pill-shaped' ? 520 : 466, 101, 799)
    Object.assign(screen, { width, height, shape, flavor })
    if (shape === 'rect') screen.radius = await number('圆角半径（像素）', 0, 0, Math.floor(Math.min(width, height) / 2))
  }
  const densities = [320, ...p.dpi.filter(n => n !== 320)]
  screen.density = Number(await choose(vscode.window.showQuickPick(densities.map(String), { title: '屏幕密度（DPI）' })))
  const runtime = await choose(vscode.window.showQuickPick([
    { label: '自动匹配 · ' + image.recommended, value: undefined },
    ...p.runtimes.map(value => ({ label: value, value })),
  ], { title: '官方模拟器运行时' }))
  const name = (await choose(vscode.window.showInputBox({ title: '设备名称', value: image.id }))).trim() || image.id
  return { board: 'official', name, version: label, screen, runtime: runtime.value }
}

export async function debugOfficial(client: Client, device: Device, ref: Session, state: State) {
  const options = [
    { label: '安装快应用…', action: 'install' },
    { label: '启动快应用', action: 'run' },
    ...(state.canStopApp ? [{ label: '停止快应用', action: 'app_stop' }] : []),
    ...(state.inspecting ? [{ label: '查看组件树', action: 'tree' }, { label: '查看堆内存', action: 'heap' }, { label: '断开 Inspector', action: 'detach' }]
      : [{ label: '启动调试并查看组件树', action: 'inspect' }]),
  ]
  const { action } = await choose(vscode.window.showQuickPick(options, { title: device.name + ' · 官方模拟器' }))
  if (action === 'tree') return vscode.commands.executeCommand('velalab.inspector.focus')
  let arg: string | undefined
  if (action === 'install')
    arg = (await choose(vscode.window.showOpenDialog({ canSelectMany: false, filters: { 快应用: ['rpk'] } })))[0].fsPath
  else if (['inspect', 'run', 'app_stop'].includes(action))
    arg = (await choose(vscode.window.showInputBox({ title: '已安装的快应用包名', ignoreFocusOut: true, validateInput: v => v.trim() ? undefined : '请输入包名' }))).trim()
  const result = await client.call('device/officialAction', { ...ref, action, arg })
  if (action === 'inspect') return vscode.commands.executeCommand('velalab.inspector.focus')
  if (action === 'detach') return vscode.window.setStatusBarMessage('Inspector 已断开', 2500)
  client.output.appendLine(device.name + ' · ' + JSON.stringify(result, null, 2))
  client.output.show(true)
}
