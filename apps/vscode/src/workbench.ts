import * as vscode from 'vscode'
import { randomUUID } from 'node:crypto'
import type { Device, Session, State } from './api'
import { Client, message } from './client'

type Selection = { device: Device; state: State; ref?: Session }
export type Bounds = [number, number, number, number]

// Views share one selection. An observation follows power cycles, while all
// operations and the frame subscription are bound to a specific running session.
export class Workbench implements vscode.Disposable {
  current?: Selection
  device?: Device
  error?: string
  private watch?: vscode.CancellationTokenSource
  private readonly changed = new vscode.EventEmitter<void>()
  readonly onChange = this.changed.event
  private readonly marked = new vscode.EventEmitter<Bounds | undefined>()
  readonly onHighlight = this.marked.event

  constructor(
    readonly context: vscode.ExtensionContext,
    readonly client: Client,
    readonly register: <T>(id: string, fn: (arg?: T) => unknown) => void,
    private readonly render: () => void,
  ) {}

  highlight(bounds?: Bounds) {
    this.marked.fire(bounds)
  }

  select(device?: Device, force = false) {
    const same = this.device?.id === device?.id
    this.device = device
    if (same && !force && this.watch && device) {
      if (this.current) {
        this.current.device = device
        this.changed.fire()
      }
      return
    }
    this.watch?.cancel()
    this.watch?.dispose()
    this.watch = undefined
    this.current = undefined
    this.error = undefined
    this.highlight()
    this.changed.fire()
    if (!device) return
    const watch = (this.watch = new vscode.CancellationTokenSource())
    const params = { id: device.id, token: randomUUID() }
    void this.client
      .stream(
        'device/observe',
        params,
        (state: State) => {
          const selected = this.device
          if (this.watch !== watch || !selected) return
          const ref = state.running && state.session ? { id: selected.id, session: state.session } : undefined
          if (
            ref?.session !== this.current?.ref?.session ||
            state.generation !== this.current?.state.generation
          )
            this.highlight()
          this.current = { device: selected, state, ref }
          if (selected.running !== state.running) {
            selected.running = state.running
            this.render()
          }
          this.changed.fire()
        },
        watch.token,
      )
      .catch((e) => {
        if (this.watch !== watch) return
        this.current = undefined
        this.error = message(e)
        this.client.output.appendLine('设备状态 · ' + this.error)
        this.changed.fire()
      })
  }

  dispose() {
    this.watch?.cancel()
    this.watch?.dispose()
    this.watch = undefined
    this.marked.dispose()
    this.changed.dispose()
  }
}
