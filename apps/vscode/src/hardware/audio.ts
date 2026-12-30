import * as vscode from 'vscode'
import { choose } from '../ui'

type Port = 'internal_dac' | 'speaker_i2s'
type Output = { capture: boolean; first: number; next: number }
export type Audio = {
  microphone: { queue: { mismatch: boolean; frames: number } }
  playback: Output
  speaker: Output | null
}
export type AudioInput =
  | { action: 'feed'; path: string }
  | { action: 'clear' }
  | { action: 'capture'; port: Port; enabled: boolean }
  | { action: 'export'; port: Port; path: string }

export type AudioRow = {
  id: Port | 'microphone'
  label: string
  description: string
  tooltip: string
  canReset: boolean
  frames: number
}

export function audioItems(audio: Audio) {
  const { frames, mismatch } = audio.microphone.queue
  const rows: AudioRow[] = [
    {
      id: 'microphone',
      label: '麦克风输入',
      description: mismatch ? '格式不匹配' : frames ? `等待输入 ${frames} 帧` : '选择 WAV 文件…',
      tooltip: '支持 16、24、32 位整数 PCM。停止模拟会清空待输入的音频。',
      canReset: frames > 0,
      frames,
    },
  ]
  function playback(id: Port, label: string, data: Output) {
    const frames = data.next - data.first
    rows.push({
      id,
      label,
      frames,
      canReset: data.capture,
      description: (data.capture ? '捕获中' : '未捕获') + ` · ${frames} 帧`,
      tooltip: '停止捕获会保留当前音频窗口，可导出到新的 WAV 文件。',
    })
  }
  playback('internal_dac', '内置输出', audio.playback)
  if (audio.speaker) playback('speaker_i2s', '扬声器', audio.speaker)
  return rows
}

export async function audioCommand(row: AudioRow, stop: boolean): Promise<AudioInput> {
  const filters = { 'WAV 音频': ['wav'] }
  const port = row.id
  if (port === 'microphone') {
    if (stop) return { action: 'clear' }
    const [file] = await choose(
      vscode.window.showOpenDialog({
        title: '选择麦克风输入',
        filters,
        canSelectMany: false,
      }),
    )
    return { action: 'feed', path: file.fsPath }
  }
  if (stop) return { action: 'capture', port, enabled: false }
  const actions = [
    {
      label: row.canReset ? '停止捕获' : row.frames ? '重新捕获并替换已录音频' : '开始捕获',
      save: false,
    },
  ]
  if (row.frames) actions.unshift({ label: '导出到新 WAV 文件…', save: true })
  const action = await choose(vscode.window.showQuickPick(actions, { title: row.label }))
  if (!action.save) return { action: 'capture', port, enabled: !row.canReset }
  const file = await choose(vscode.window.showSaveDialog({ title: '导出到新 WAV 文件', filters }))
  return { action: 'export', port, path: file.fsPath }
}
