import * as vscode from 'vscode'
import { homedir } from 'node:os'
import { ResponseError } from 'vscode-jsonrpc/node'
import type { Session, Source } from './api'
import { message } from './client'
import type { Workbench } from './workbench'
import type { registerHardware } from './hardware'

type Instance = { id: string }
export type DebugMethods = {
  'device/archive': [Instance & { source: Source }, unknown]
  'device/hostLogs': [Instance, unknown]
  'device/overview': [Instance & { section: string }, unknown]
  'device/diagnostics': [Session & { section: string; path?: string }, unknown]
  'device/catalog': [Instance, unknown]
  'device/settings': [Session & { key: string; value?: unknown }, unknown]
  'device/actions': [Session & { steps: unknown[] }, unknown]
  'device/phone': [Session & { request: object }, unknown]
}
const panels = ['logView', 'diagnostics', 'actions', 'phone', 'system', 'controls'] as const
type Panel = (typeof panels)[number]
export type OpenPanel = (name: Panel, intent?: object) => Promise<void>

// Bind every operation to the selection that rendered the controls. A webview
// can never supply the instance or session used to execute a request.
export function registerPanels(w: Workbench, hardware: ReturnType<typeof registerHardware>): OpenPanel {
  const media = vscode.Uri.joinPath(w.context.extensionUri, 'media')
  const live = new Map<Panel, () => void>()
  const intents = new Map<Panel, { device?: string; data: object }>()

  for (const name of panels) {
    w.context.subscriptions.push(
      vscode.window.registerWebviewViewProvider(
        'velalab.' + name,
        {
          resolveWebviewView(view) {
            const web = view.webview
            let ready = false
            let previous = ''
            let bindingEpoch = 0
            let sequence: vscode.CancellationTokenSource | undefined
            let binding = ''
            function sync() {
              const current = w.current
              const key = JSON.stringify([w.device?.id, current?.ref?.session, current?.state.generation])
              if (binding !== key) {
                sequence?.cancel()
                bindingEpoch++
                binding = key
              }
              if (!ready || !view.visible) return
              const state = {
                type: 'context',
                epoch: bindingEpoch,
                name: w.device?.name,
                error: w.error || (current?.state.official && name !== 'logView' ? '此工具仅适用于真机固件模拟器' : undefined),
                ...current?.state,
              }
              const next = JSON.stringify(state)
              const intent = current && intents.get(name)
              if (next === previous && !intent) return
              previous = next
              if (intent || !w.device) intents.delete(name)
              void web.postMessage({
                ...state,
                intent: intent && intent.device === w.device?.id ? intent.data : undefined,
              })
            }
            async function perform(op: string, data: any) {
              if (op === 'copy') return vscode.env.clipboard.writeText(data.text)
              if (name === 'logView' && op === 'save') {
                const uri = await vscode.window.showSaveDialog({
                  defaultUri: vscode.Uri.file(homedir() + '/velalab.log'),
                  filters: { 日志: ['log', 'txt'] },
                })
                if (!uri) return
                await vscode.workspace.fs.writeFile(uri, Buffer.from(data.text))
                return uri.fsPath
              }
              const instance = w.device
              if (!instance) throw new Error('请选择设备')
              const id = instance.id
              const ref = w.current?.ref
              if (name === 'logView') {
                if (op === 'host') return w.client.call('device/hostLogs', { id })
                if (op === 'read')
                  return ref
                    ? w.client.call('device/logs', { ...ref, source: data.source, cursor: data.cursor })
                    : w.client.call('device/archive', { id, source: data.source })
              }
              if (name === 'diagnostics' && ['overview', 'faults'].includes(op))
                return w.client.call('device/overview', { id, section: op })
              if (!ref) throw new Error('设备已关机')
              switch (name) {
                case 'diagnostics':
                  return w.client.call('device/diagnostics', { ...ref, section: op, path: data.path })
                case 'system':
                  if (op === 'catalog') return w.client.call('device/catalog', { id })
                  return w.client.call('device/settings', { ...ref, key: data.key, value: data.value })
                case 'controls':
                  return hardware(ref, data.type, data.value, op === 'reset')
                case 'actions':
                  if (op === 'stop') return sequence?.cancel()
                  if (op === 'run') {
                    const source = (sequence = new vscode.CancellationTokenSource())
                    try {
                      return await w.client.call(
                        'device/actions',
                        { ...ref, steps: data.steps },
                        source.token,
                      )
                    } finally {
                      if (sequence === source) sequence = undefined
                      source.dispose()
                    }
                  }
                  return w.client.call('device/display', { id })
                case 'phone':
                  if (op === 'display') return w.client.call('device/display', { id })
                  if (op === 'file') {
                    const file = await vscode.window.showOpenDialog({
                      title: '发送 Interconnect 文件',
                      canSelectMany: false,
                    })
                    if (!file) return null
                    if (ref.session !== w.current?.ref?.session || id !== w.device?.id)
                      throw new vscode.CancellationError()
                    data = { package: data.package, path: file[0].fsPath }
                  }
                  return w.client.call('device/phone', { ...ref, request: { ...data, op } })
              }
            }
            web.options = { enableScripts: true, localResourceRoots: [media] }
            const listeners = [
              web.onDidReceiveMessage(async ({ type, seq, epoch, op, data }) => {
                if (type === 'ready') {
                  ready = true
                  previous = ''
                  sync()
                  return
                }
                if (type !== 'call' || epoch !== bindingEpoch) return
                const response = { type: 'reply', seq, epoch }
                try {
                  const value = await perform(op, data)
                  if (ready) void web.postMessage({ ...response, value })
                } catch (error) {
                  const details = error instanceof ResponseError ? error.data : undefined
                  if (ready) void web.postMessage({ ...response, error: message(error), details })
                }
              }),
              w.onChange(sync),
              view.onDidChangeVisibility(() => {
                previous = ''
                sync()
              }),
              view.onDidDispose(() => {
                ready = false
                sequence?.cancel()
                live.delete(name)
                listeners.forEach((s) => s.dispose())
              }),
            ]
            live.set(name, sync)
            const url = web.asWebviewUri(media).toString()
            web.html =
              '<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">' +
              '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src ' +
              web.cspSource +
              '; script-src ' +
              web.cspSource +
              ';">' +
              '<link rel="stylesheet" href="' +
              url +
              '/panel.css">' +
              '<script type="module" src="' +
              url +
              '/' +
              name +
              '.js"></script></head>' +
              '<body><header id="tools"></header><main></main><footer role="status"></footer></body></html>'
          },
        },
        { webviewOptions: { retainContextWhenHidden: true } },
      ),
    )
  }
  return async (name, data) => {
    if (data) intents.set(name, { device: w.device?.id, data })
    await vscode.commands.executeCommand('velalab.' + name + '.focus', { preserveFocus: true })
    live.get(name)?.()
  }
}
