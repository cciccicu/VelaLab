import { useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ArrowDown, ArrowUp, Code2, Play, Plus, X } from 'lucide-react'
import { ActionMenu } from './ActionMenu'
import { Picker } from './Picker'
import type { Model } from './api'
import './actions.css'

const labels = { wake: '唤醒', screen_off: '灭屏', delay: '等待', tap: '点击', swipe: '滑动', button: '按键', crown: '旋转表冠' }
const buttons = { home: '主键', down: '下键', sport: '运动键' }
type Kind = keyof typeof labels
type Step = { type: Kind; button?: keyof typeof buttons } & Partial<Record<keyof typeof fields, number>>
const fields = {
  x: 'X',
  y: 'Y',
  to_x: '终点 X',
  to_y: '终点 Y',
  duration_ms: '时长 (ms)',
  steps: '步数',
}

function initial(type: Kind, model: Model): Step {
  const [width, height] = model.screen
  const x = Math.floor(width / 2)
  const y = Math.floor(height / 2)
  switch (type) {
    case 'wake':
    case 'screen_off':
      return { type }
    case 'delay':
      return { type, duration_ms: 300 }
    case 'tap':
      return { type, x, y, duration_ms: 100 }
    case 'swipe':
      return { type, x, y, to_x: x, to_y: Math.floor(y / 2), duration_ms: 300 }
    case 'button':
      return { type, button: model.buttons[0], duration_ms: 100 }
    case 'crown':
      return { type, steps: 1 }
  }
}

type Props = { token: string; instance: string; raw: boolean; model: Model }
export function Actions({ model, ...device }: Props) {
  const list = useRef<HTMLOListElement>(null)
  const [steps, setSteps] = useState<Step[]>([])
  const [json, setJson] = useState<string>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [result, setResult] = useState('')
  function change(next: Step[]) {
    setSteps(next)
    setError('')
    setResult('')
  }
  function add(kind: Kind) {
    change([...steps, initial(kind, model)])
    requestAnimationFrame(() => {
      if (list.current) list.current.scrollTop = list.current.scrollHeight
    })
  }
  function move(i: number, to: number) {
    const next = steps.slice()
    next.splice(to, 0, ...next.splice(i, 1))
    change(next)
  }
  function toggleEditor() {
    if (json === undefined) return setJson(JSON.stringify(steps, null, 2))
    try {
      const next = JSON.parse(json)
      if (
        !Array.isArray(next) ||
        next.some((item) => typeof item?.type !== 'string' || !Object.hasOwn(labels, item.type))
      )
        throw new Error('请输入由设备操作组成的数组')
      change(next)
      setJson(undefined)
    } catch (e) {
      setError(String(e))
    }
  }
  async function run() {
    setBusy(true)
    setError('')
    setResult('')
    try {
      const done = await invoke<{ type: Kind; sent?: boolean }[]>('diagnostic', {
        ...device,
        kind: 'actions',
        arg: json ?? JSON.stringify(steps),
      })
      setResult(
        '已完成 ' +
          done.length +
          ' 步' +
          (done.some((s) => s.type === 'wake' && !s.sent) ? ' · 设备已亮屏，跳过唤醒' : ''),
      )
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="device-actions">
      <header>
        {json === undefined && (
          <ActionMenu label="添加操作" title="添加操作" icon={<Plus />} disabled={busy}>
            {(Object.keys(labels) as Kind[]).map((kind) => (
              <button
                key={kind}
                disabled={(kind === 'button' && !model.buttons.length) || (kind === 'crown' && !model.crown)}
                onClick={() => add(kind)}
              >
                {labels[kind]}
              </button>
            ))}
          </ActionMenu>
        )}
        {json !== undefined && (
          <button
            disabled={busy}
            onClick={() => {
              setJson(undefined)
              setError('')
              setResult('')
            }}
          >
            取消
          </button>
        )}
        <div className="spacer" />
        <button disabled={busy} onClick={toggleEditor}>
          <Code2 />
          {json === undefined ? 'JSON' : '应用到列表'}
        </button>
        <button className="primary" onClick={run} disabled={busy || !(json ?? steps).length}>
          <Play />
          {busy ? '执行中…' : '执行'}
        </button>
      </header>
      <small>设备坐标 {model.screen.join(' × ')} · 等待使用宿主时间</small>
      {json !== undefined ? (
        <textarea
          aria-label="连续操作数组"
          spellCheck={false}
          disabled={busy}
          value={json}
          onChange={(e) => {
            setJson(e.target.value)
            setError('')
            setResult('')
          }}
        />
      ) : (
        <ol ref={list}>
          {!steps.length && <li className="empty-actions">从「添加操作」开始，或在 JSON 中粘贴动作数组。</li>}
          {steps.map((step, i) => {
            const sample = initial(step.type, model)
            const update = (patch: Partial<Step>) =>
              change(steps.map((s, index) => (index === i ? { ...s, ...patch } : s)))
            return (
              <li key={i}>
                <div className="row">
                  <strong>
                    {i + 1}. {labels[step.type]}
                  </strong>
                  <div className="spacer" />
                  <button
                    className="icon"
                    aria-label="上移"
                    disabled={busy || !i}
                    onClick={() => move(i, i - 1)}
                  >
                    <ArrowUp />
                  </button>
                  <button
                    className="icon"
                    aria-label="下移"
                    disabled={busy || i + 1 === steps.length}
                    onClick={() => move(i, i + 1)}
                  >
                    <ArrowDown />
                  </button>
                  <button
                    className="icon"
                    aria-label="删除此操作"
                    disabled={busy}
                    onClick={() => change(steps.filter((_, n) => n !== i))}
                  >
                    <X />
                  </button>
                </div>
                {step.type === 'button' && (
                  <Picker
                    label="设备按键"
                    disabled={busy}
                    value={step.button}
                    options={model.buttons.map((value) => ({ value, label: buttons[value] }))}
                    onChange={(button) => update({ button })}
                  />
                )}
                {(Object.keys(fields) as (keyof typeof fields)[]).map(
                  (key) =>
                    key in sample && (
                      <label key={key}>
                        {fields[key]}
                        <input
                          type="number"
                          disabled={busy}
                          value={step[key] ?? ''}
                          placeholder={
                            key === 'duration_ms' && step.type !== 'delay' ? String(sample[key]) : ''
                          }
                          onChange={(e) =>
                            update({ [key]: e.target.value === '' ? undefined : e.target.valueAsNumber })
                          }
                        />
                      </label>
                    ),
                )}
              </li>
            )
          })}
        </ol>
      )}
      {result && <span role="status">{result}</span>}
      {error && <pre className="error-line">{error}</pre>}
    </div>
  )
}
