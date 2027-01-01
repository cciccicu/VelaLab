import * as vscode from 'vscode'
import { randomUUID } from 'node:crypto'
import { readFileSync } from 'node:fs'
import type { Bounds, Workbench } from './workbench'
import type { Button, Session } from './api'
import { message } from './client'

type ViewMessage = { id?: string; session?: string } & (
  | { type: 'input'; token: string; event: object }
  | { type: 'key'; button: Button; duration: number }
  | { type: 'pick'; xy: [number, number] }
  | { type: 'ready' | 'select' | 'refresh' | 'reconnect' | 'start' | 'stop' | 'screenshot' | 'wake' | 'pause' | 'resume' }
)

type Frame = { png: string } | { error: string }
type Stream = { session: string; token: string; stop: vscode.CancellationTokenSource }

export function registerPreview(w: Workbench) {
  const media = vscode.Uri.joinPath(w.context.extensionUri, 'media')
  const source = readFileSync(vscode.Uri.joinPath(media, 'preview.html').fsPath, 'utf8')
  let mark: Bounds | undefined
  w.context.subscriptions.push(
    w.onHighlight((bounds) => {
      mark = bounds
    }),
    vscode.window.registerWebviewViewProvider(
      'velalab.preview',
      {
        resolveWebviewView(view) {
          const web = view.webview
          const listeners: vscode.Disposable[] = []
          let ready = false
          let selected: string | undefined
          let channel: Stream | undefined
          let failed: string | undefined
          let displayRequest = 0
          const post = (data: object) => {
            if (ready && view.visible) void web.postMessage(data)
          }
          function stop() {
            channel?.stop.cancel()
            channel?.stop.dispose()
            channel = undefined
          }
          function error(e: unknown) {
            const detail = message(e)
            w.client.output.appendLine('模拟器 · ' + detail)
            post({ type: 'error', detail })
          }
          function start(ref: Session) {
            const key = randomUUID()
            const cancel = new vscode.CancellationTokenSource()
            channel = { session: ref.session, token: key, stop: cancel }
            post({ type: 'begin', token: key })
            void w.client
              .stream(
                'device/preview',
                { ...ref, token: key },
                (frame: Frame) => {
                  if (channel?.token !== key) return
                  if ('error' in frame) error(frame.error)
                  else post({ type: 'frame', token: key, png: frame.png })
                },
                cancel.token,
              )
              .catch((e) => {
                if (channel?.token !== key) return
                failed = ref.session
                stop()
                w.client.output.appendLine('实时画面 · ' + message(e))
                post({ type: 'disconnected', detail: message(e) })
              })
          }
          async function loadDisplay(id: string, request: number) {
            const display = await w.client.call('device/display', { id })
            if (displayRequest !== request) return
            post({ type: 'display', display })
            if (mark) post({ type: 'mark', bounds: mark })
            const skin = await w.client.call('device/skin', { id })
            if (displayRequest === request) post({ type: 'skin', skin })
          }
          function sync() {
            if (!ready || !view.visible) return
            const device = w.device
            const { state, ref } = w.current ?? {}
            if (selected !== device?.id) {
              stop()
              selected = device?.id
              failed = undefined
              displayRequest++
              post({ type: 'reset', id: selected })
              if (selected) {
                const request = displayRequest
                void loadDisplay(selected, request).catch((e) => {
                  if (request === displayRequest) error(e)
                })
              }
            }
            const show = ref && state?.screen && state.screen !== 'off' && !state.fault
            if (channel && (!show || channel.session !== ref?.session)) stop()
            if (failed !== ref?.session) failed = undefined
            post({
              type: 'state',
              name: device?.name,
              version: device?.version,
              state,
              error: w.error,
              id: device?.id,
              available: w.client.available,
            })
            post({ type: 'mark', bounds: mark })
            if (show && !channel && !failed) start(ref)
          }

          async function receive(data: ViewMessage) {
            if (data.type === 'ready') {
              stop()
              selected = undefined
              ready = true
              sync()
              return
            }
            if (!view.visible || data.id !== w.device?.id) return
            if (data.type === 'input') {
              if (channel && data.token === channel.token)
                await w.client.previewEvent(channel.token, data.event)
              return
            }
            if (data.type === 'select') return vscode.commands.executeCommand('velalab.selectDevice')
            if (data.type === 'refresh') return vscode.commands.executeCommand('velalab.refresh')
            if (!w.device) return
            if (data.type === 'reconnect') {
              failed = undefined
              stop()
              sync()
              return
            }
            if (data.type === 'start' || data.type === 'stop' || data.type === 'screenshot') {
              return vscode.commands.executeCommand('velalab.' + data.type, w.device)
            }
            const ref = w.current?.ref
            if (!ref || data.session !== ref.session) return
            if (data.type === 'pause') return w.client.call('device/pause', ref)
            if (data.type === 'resume') return w.client.call('device/resume', ref)
            if (data.type === 'pick') return vscode.commands.executeCommand('velalab.pickWidgetAt', data.xy)
            if (data.type === 'wake') await w.client.call('device/wake', ref)
            if (data.type === 'key') {
              await w.client.call('device/button', { ...ref, button: data.button, duration: data.duration })
            }
          }
          web.options = { enableScripts: true, localResourceRoots: [media] }
          listeners.push(
            w.onChange(sync),
            w.onHighlight((bounds) => post({ type: 'mark', bounds })),
            web.onDidReceiveMessage((data) => {
              void receive(data).catch(error)
            }),
            view.onDidChangeVisibility(() => {
              if (view.visible) sync()
              else {
                stop()
                selected = undefined
                displayRequest++
              }
            }),
            view.onDidDispose(() => {
              ready = false
              stop()
              displayRequest++
              listeners.forEach((s) => s.dispose())
            }),
          )
          web.html = source
            .replaceAll('@webview', web.cspSource)
            .replaceAll('@mediaRoot', web.asWebviewUri(media).toString())
        },
      },
      { webviewOptions: { retainContextWhenHidden: true } },
    ),
  )
}
