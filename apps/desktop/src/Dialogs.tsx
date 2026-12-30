import { useEffect, useRef, useState, type ReactNode } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ChevronDown, FolderOpen, Moon, Sun, Monitor, X } from 'lucide-react'
import type { Controller } from './useDevice'
import { pickFile, type Preferences } from './api'
import { Picker } from './Picker'
import { DeviceClock } from './DeviceClock'

export type DialogName = 'new' | 'settings' | 'config' | 'delete' | 'force' | 'restart'
type Service = 'enabled' | 'disabled' | 'removed'
type Config = { display_name: string; debug_service: Service; development_setup: { language: string } | null }

function available(used: string[], label: (n: number) => string) {
  const taken = new Set(used)
  let n = 1
  while (taken.has(label(n))) n++
  return label(n)
}

const languages = new Map([
  ['zh_CN', '简体中文'],
  ['zh_TW', '繁体中文'],
  ['en_US', '英语'],
  ['ja_JP', '日语'],
  ['ko_KR', '韩语'],
  ['de_DE', '德语'],
  ['fr_FR', '法语'],
])
const titles = {
  new: '新建设备',
  settings: '桌面设置',
  config: '设备配置',
  delete: '删除设备',
  force: '强制关机',
  restart: '重启设备',
}
const themes = [
  ['light', '浅色', Sun],
  ['dark', '深色', Moon],
  ['auto', '跟随系统', Monitor],
] as const

function Switch({
  label,
  detail,
  value,
  onChange,
  disabled = false,
}: {
  label: string
  detail?: string
  value: boolean
  onChange: (b: boolean) => void
  disabled?: boolean
}) {
  return (
    <label className="switch-row">
      <span>
        {label}
        {detail && <small>{detail}</small>}
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={value}
        onChange={(e) => onChange(e.target.checked)}
        disabled={disabled}
      />
    </label>
  )
}

type SystemInfo = { locale: string | null; time_zone: string | null; tutorial: boolean | null }

function DeviceSystem({ ctl }: { ctl: Controller }) {
  const { instance, token } = ctl
  const [system, setSystem] = useState<SystemInfo>()
  const [error, setError] = useState('')
  useEffect(() => {
    if (!token) return
    let live = true
    void invoke<string>('diagnostic', { instance, token, kind: 'system', arg: '', raw: false })
      .then((result) => {
        if (live) setSystem(JSON.parse(result))
      })
      .catch((e) => {
        if (live) setError(String(e))
      })
    return () => {
      live = false
    }
  }, [token, instance])

  if (!token) return <small>启动并连接设备后可查看系统设置。</small>
  return (
    <>
      <h3>系统当前值</h3>
      {error ? (
        <div className="error-line">{error}</div>
      ) : system ? (
        <dl className="device-values">
          <dt>语言</dt>
          <dd>{system.locale ? (languages.get(system.locale) ?? system.locale) : '未报告'}</dd>
          <dt>时区</dt>
          <dd>{system.time_zone ?? '未报告'}</dd>
          <dt>首次教程</dt>
          <dd>{system.tutorial == null ? '未报告' : system.tutorial ? '已开启' : '已关闭'}</dd>
        </dl>
      ) : (
        <small>正在读取设备设置…</small>
      )}
      <h3>设备时间</h3>
      <DeviceClock token={token} />
    </>
  )
}

type Props = {
  ctl: Controller
  page: DialogName
  onPage: (page?: DialogName) => void
  prefs: Preferences
  change: (p: Partial<Preferences>) => void
  resetLayout: () => void
}

export function Dialogs({ ctl, page, onPage, prefs, change, resetLayout }: Props) {
  const [section, setSection] = useState(page === 'config' ? '实例配置' : '外观与布局')
  const system = page === 'config' && section === '设备系统'
  const ref = useRef<HTMLDialogElement>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const create = page === 'new',
    config = page === 'config',
    settings = page === 'settings'
  const locked = config && ctl.running
  const [loaded, setLoaded] = useState(!config)
  const { models, items } = ctl.catalogue
  const [model, setModel] = useState(ctl.model || models[0])
  const [version, setVersion] = useState(model.versions[0])
  const [editedName, setEditedName] = useState<string>()
  const [ota, setOta] = useState('')
  const [service, setService] = useState<Service>('enabled')
  const [language, setLanguage] = useState('zh_CN')
  const [setup, setSetup] = useState(create)
  const instance = create
    ? available(
        items.map((d) => d.instance.toLowerCase()),
        (n) => 'device-' + n,
      )
    : ctl.instance
  const name =
    editedName ??
    (create
      ? available(
          items.map((d) => d.display_name),
          (n) => (n === 1 ? model.name : model.name + '（' + n + '）'),
        )
      : (ctl.current?.display_name ?? ''))
  // Some firmware variants share a retail model name.
  const variants = models.filter((m) => m.name === model.name)
  const choices = models.filter((m, i) => models.findIndex((other) => other.name === m.name) === i)
  useEffect(() => {
    const modal = ref.current!
    modal.showModal()
    if (create) modal.querySelector<HTMLButtonElement>('.picker-button')?.focus()
    return () => modal.close()
  }, [])
  useEffect(() => {
    if (!config) return
    let live = true
    void invoke<Config>('configure', { instance, settings: null })
      .then((c) => {
        if (!live) return
        setEditedName(c.display_name)
        setService(c.debug_service)
        setSetup(!!c.development_setup)
        setLanguage(c.development_setup?.language || 'zh_CN')
        setLoaded(true)
      })
      .catch((e) => setError(String(e)))
    return () => {
      live = false
    }
  }, [config, instance])
  async function save() {
    if (settings || locked || system) {
      onPage()
      return
    }
    setBusy(true)
    setError('')
    try {
      const settings = {
        display_name: name.trim(),
        service,
        language: setup && service === 'enabled' ? language.trim() : null,
      }
      if (create) {
        await invoke('create_device', {
          instance,
          model: model.id,
          version,
          ota: ota.trim().replace(/^"|"$/g, '') || null,
          settings,
        })
      } else if (config) {
        await invoke('configure', { instance, settings })
      } else await invoke('power', { instance, action: page })
      await ctl.refresh(instance, true)
      onPage()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  const form = (children: ReactNode) => <fieldset disabled={busy || locked || !loaded}>{children}</fieldset>
  const dangerous = page === 'delete' || page === 'force'
  async function chooseFolder() {
    setError('')
    try {
      const path = await invoke<string | null>('pick_folder')
      if (path) change({ screenshotDir: path })
    } catch (e) {
      setError(String(e))
    }
  }
  return (
    <dialog
      ref={ref}
      className="prefs"
      data-page={page}
      aria-label={titles[page]}
      onCancel={(e) => {
        e.preventDefault()
        if (!busy) onPage()
      }}
      onClick={(e) => {
        if (e.target === ref.current && !busy) onPage()
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault()
          void save()
        }}
      >
        <header>
          <h2>{titles[page]}</h2>
          <div className="spacer" />
          <button type="button" className="icon" disabled={busy} aria-label="关闭" onClick={() => onPage()}>
            <X />
          </button>
        </header>
        {(settings || config) && (
          <nav className="pref-tabs">
            {(config ? ['实例配置', '设备系统'] : ['外观与布局', '截图', '快捷键']).map((item) => (
              <button
                type="button"
                key={item}
                aria-pressed={section === item}
                onClick={() => setSection(item)}
              >
                {item}
              </button>
            ))}
          </nav>
        )}
        <div className="dialog-content">
          {settings && section === '外观与布局' && (
            <>
              <h3>主题</h3>
              <div className="themes" role="group" aria-label="主题">
                {themes.map(([id, title, Icon]) => (
                  <button
                    type="button"
                    key={id}
                    aria-pressed={prefs.theme === id}
                    onClick={() => change({ theme: id })}
                  >
                    <Icon />
                    {title}
                  </button>
                ))}
              </div>
              <h3>模拟器画面</h3>
              <Switch
                label="显示表壳与表带"
                detail={prefs.raw ? '关闭原始画布后可显示设备外观' : '使用本机 SDK 中匹配的设备外观'}
                value={prefs.skin}
                disabled={prefs.raw}
                onChange={(skin) => change({ skin })}
              />
              <Switch
                label="显示原始画布"
                detail="查看屏幕轮廓外的像素，截图也会保留这些内容"
                value={prefs.raw}
                onChange={(raw) => change({ raw })}
              />
              <div className="switch-row">
                <span>
                  窗口布局<small>展开设备栏，调试工具停靠到右侧</small>
                </span>
                <button type="button" className="outline" onClick={resetLayout}>
                  恢复默认布局
                </button>
              </div>
            </>
          )}
          {settings && section === '截图' && (
            <>
              <Switch
                label="直接保存到指定文件夹"
                detail="关闭时，每次截图都会弹出另存为对话框。"
                value={!!prefs.screenshotDir}
                onChange={(v) => (v ? void chooseFolder() : change({ screenshotDir: undefined }))}
              />
              {prefs.screenshotDir && (
                <div className="row">
                  <input readOnly value={prefs.screenshotDir} title={prefs.screenshotDir} />
                  <button type="button" className="outline" onClick={chooseFolder}>
                    <FolderOpen />
                    更改
                  </button>
                </div>
              )}
              <small>保存 PNG 原尺寸画面，不包含表壳和调试标记。</small>
            </>
          )}
          {settings && section === '快捷键' && (
            <>
              <Switch
                label="启用桌面快捷键"
                detail="输入文字或使用终端时保留原有按键。"
                value={prefs.shortcuts}
                onChange={(shortcuts) => change({ shortcuts })}
              />
              {[
                ['截取屏幕', 'Ctrl', 'Shift', 'S'],
                ['显示或隐藏设备栏', 'Ctrl', 'B'],
                ['打开桌面设置', 'Ctrl', ','],
              ].map(([action, ...keys]) => (
                <div className="switch-row" key={action}>
                  {action}
                  <span className="keycap-row">
                    {keys.map((key) => (
                      <kbd key={key}>{key}</kbd>
                    ))}
                  </span>
                </div>
              ))}
            </>
          )}
          {system && <DeviceSystem key={ctl.token} ctl={ctl} />}
          {(create || (config && !system)) &&
            form(
              <>
                {create ? (
                  <div className="field">
                    <span>设备型号</span>
                    <Picker
                      label="设备型号"
                      search="搜索设备型号"
                      value={model.name}
                      options={choices.map((m) => {
                        const [w, h] = m.screen
                        return {
                          value: m.name,
                          label: m.name + (m.experimental ? '（实验）' : ''),
                          detail: w + ' × ' + h,
                          icon: (
                            <span
                              aria-hidden
                              className={'glyph ' + (w === h ? 'round' : h > w * 2 ? 'band' : 'rect')}
                            />
                          ),
                        }
                      })}
                      onChange={(name) => {
                        const next = choices.find((m) => m.name === name)!
                        setModel(next)
                        setVersion(next.versions[0])
                        if (!editedName?.trim()) setEditedName(undefined)
                      }}
                    />
                  </div>
                ) : (
                  <div className="device-info">
                    {model.name} · {ctl.current?.version}
                    {locked && <small>关机后可修改配置或删除设备</small>}
                  </div>
                )}
                <label className="field">
                  设备名称
                  <input
                    value={name}
                    placeholder={model.name}
                    onFocus={(e) => {
                      if (editedName === undefined) e.target.select()
                    }}
                    onChange={(e) => setEditedName(e.target.value)}
                    required
                  />
                </label>
                <details>
                  <summary>
                    <ChevronDown />
                    高级选项
                  </summary>
                  {create && (
                    <>
                      <div className="field inline">
                        <span>固件版本</span>
                        <Picker
                          label="固件版本"
                          value={model.id + '@' + version}
                          options={variants.flatMap((m) =>
                            m.versions.map((v) => ({ value: m.id + '@' + v, label: v })),
                          )}
                          onChange={(key) => {
                            const [id, version] = key.split('@')
                            setModel(variants.find((m) => m.id === id)!)
                            setVersion(version)
                          }}
                        />
                      </div>
                      <label className="field">
                        本地全量固件
                        <div className="row">
                          <input
                            placeholder="留空使用缓存或自动下载"
                            value={ota}
                            onChange={(e) => setOta(e.target.value)}
                          />
                          <button
                            type="button"
                            className="outline"
                            onClick={() =>
                              pickFile()
                                .then((path) => {
                                  if (path) setOta(path)
                                })
                                .catch((e) => setError(String(e)))
                            }
                          >
                            <FolderOpen />
                            浏览
                          </button>
                        </div>
                      </label>
                    </>
                  )}
                  <div className="field inline">
                    <span>设备端调试工具</span>
                    <Picker<Service>
                      label="设备端调试工具"
                      value={service}
                      onChange={setService}
                      options={[
                        { value: 'enabled', label: '启用' },
                        ...(!create ? [{ value: 'disabled' as const, label: '停用，保留配置' }] : []),
                        { value: 'removed', label: create ? '不安装' : '移除工具与初始化配置' },
                      ]}
                    />
                  </div>
                  <small>NSH、设备文件和应用数据管理需要 Guest Tools。</small>
                  {service === 'enabled' && (
                    <>
                      <Switch
                        label="自动初始化"
                        detail="首次开机时确认虚拟配对、跳过教程并设置语言"
                        value={setup}
                        onChange={setSetup}
                      />
                      {setup && (
                        <div className="field inline">
                          <span>初始语言</span>
                          <Picker
                            label="初始语言"
                            value={languages.has(language) ? language : ''}
                            onChange={setLanguage}
                            options={[
                              ...Array.from(languages, ([value, label]) => ({ value, label })),
                              { value: '', label: '其他语言' },
                            ]}
                          />
                        </div>
                      )}
                      {setup && !languages.has(language) && (
                        <label className="field inline">
                          语言代码
                          <input
                            value={language}
                            placeholder="例如 es_ES"
                            required
                            onChange={(e) => setLanguage(e.target.value)}
                          />
                        </label>
                      )}
                    </>
                  )}
                </details>
              </>,
            )}
          {page === 'delete' && <p>确定删除「{name}」和它的全部存档？此操作无法撤销。</p>}
          {page === 'force' && <p>强制结束「{name}」可能导致未保存的数据丢失。</p>}
          {page === 'restart' && <p>重启「{name}」将断开当前调试会话。</p>}
          {error && <div className="error-line">{error}</div>}
          {busy && (
            <div className="progress">
              <i />
              {create ? '正在准备固件和设备镜像…' : '正在处理…'}
            </div>
          )}
        </div>
        <footer>
          <div className="spacer" />
          {!settings && !locked && !system && (
            <button type="button" disabled={busy} onClick={() => onPage()}>
              取消
            </button>
          )}
          <button
            type="submit"
            className={dangerous ? 'destructive' : 'primary'}
            disabled={busy || (!system && (!loaded || ((create || config) && !name.trim())))}
          >
            {settings || locked || system ? '完成' : create ? '创建设备' : config ? '保存' : titles[page]}
          </button>
        </footer>
      </form>
    </dialog>
  )
}
