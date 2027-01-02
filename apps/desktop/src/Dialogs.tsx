import { useEffect, useRef, useState, type ReactNode } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ChevronDown, FolderOpen, Moon, Sun, Monitor, X } from 'lucide-react'
import type { Controller } from './useDevice'
import { pickFile, type Model, type Preferences } from './api'
import { Picker } from './Picker'
import { DeviceSystem } from './DeviceSystem'
import { useOfficialCreate } from './OfficialCreate'
import { CreationView, useCreation } from './CreationView'
import { DataDirectory, FirmwareCache, UpdateCheck } from './Maintenance'
import { modifier } from './platform'

export type DialogName = 'new' | 'official' | 'settings' | 'config' | 'system' | 'delete' | 'force' | 'restart' | 'clone' | 'reset'
type Service = 'enabled' | 'disabled' | 'removed'
type Config = { display_name: string; debug_service: Service; development_setup: { language: string } | null }

function canopusSupport(models: Model[]) {
  if (!models.some((m) => m.canopusVersions.length)) return '不支持 Canopus'
  return models.every((m) => m.canopusVersions.length === m.versions.length)
    ? '支持 Canopus'
    : '部分固件支持 Canopus'
}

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
  official: '新建设备',
  settings: '设置',
  config: '实例配置',
  system: '设备系统设置',
  delete: '删除设备',
  clone: '克隆设备',
  reset: '恢复出厂设置',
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

type Props = {
  ctl: Controller
  page: DialogName
  initialSection?: string
  onPage: (page?: DialogName) => void
  prefs: Preferences
  change: (p: Partial<Preferences>) => void
  resetLayout: () => void
}

export function Dialogs({ ctl, page, initialSection, onPage, prefs, change, resetLayout }: Props) {
  const [section, setSection] = useState(initialSection ?? '外观与布局')
  useEffect(() => {
    if (initialSection) setSection(initialSection)
  }, [initialSection])
  const system = page === 'system'
  const ref = useRef<HTMLDialogElement>(null)
  const [busy, setBusy] = useState(false)
  const creation = useCreation()
  const sdk = page === 'official'
  const official = useOfficialCreate(ctl, sdk)
  const [error, setError] = useState('')
  const create = page === 'new',
    config = page === 'config',
    settings = page === 'settings'
  const locked = config && ctl.running
  const [loaded, setLoaded] = useState(!config)
  const { items } = ctl.catalogue
  const models = ctl.catalogue.models.filter((m) => !m.official)
  const choices = models.filter((m) => m.id === m.variant?.primary)
  const [model, setModel] = useState(() => {
    if (!create && ctl.model) return ctl.model
    return choices.find((m) => m.id === ctl.model?.variant?.primary) ?? choices[0]
  })
  const [showExtra, setShowExtra] = useState(false)
  const [advancedOpen, setAdvancedOpen] = useState(config)
  const [version, setVersion] = useState(model.versions[0])
  const [editedName, setEditedName] = useState<string>()
  const [ota, setOta] = useState('')
  const [service, setService] = useState<Service>('enabled')
  const [language, setLanguage] = useState('zh_CN')
  const [setup, setSetup] = useState(create)
  const instance = create || page === 'clone'
    ? available(
        items.map((d) => d.instance.toLowerCase()),
        (n) => 'device-' + n,
      )
    : ctl.instance
  const name =
    editedName ??
    (page === 'clone'
      ? available(items.map((d) => d.display_name), (n) => ctl.current!.display_name + ' 副本 ' + n)
      : create
      ? available(
          items.map((d) => d.display_name),
          (n) => (n === 1 ? model.name : model.name + '（' + n + '）'),
        )
      : (ctl.current?.display_name ?? ''))
  const variants = models.filter((m) => m.variant?.primary === model.variant?.primary)
  const visibleVariants = variants.filter((m) => showExtra || !m.variant?.advanced)
  function selectBoard(id: string) {
    const next = models.find((m) => m.id === id)!
    setModel(next)
    setVersion(next.versions[0])
    setOta('')
    if (!editedName?.trim()) setEditedName(undefined)
  }
  useEffect(() => {
    setError('')
  }, [page])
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
      .catch((e) => {
        if (live) setError(String(e))
      })
    return () => {
      live = false
    }
  }, [config, instance])
  const localOnly = create && !!model.localFirmwareOnly
  const firmwareFile = (
    <label className="field">
      本地全量固件
      <div className="row">
        <input
          placeholder={create ? (localOnly ? '必须选择本地全量固件（不支持在线下载）' : '留空使用缓存或自动下载') : '留空使用原先的全量包'}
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
  )
  async function save() {
    if (busy || system) return
    if (settings || locked) {
      onPage()
      return
    }
    setBusy(true)
    setError('')
    let warning: string | null = null
    try {
      if (sdk) {
        await ctl.refresh(await official.create(), true)
        onPage()
        return
      }
      if (localOnly && !ota.trim().replace(/^"|"$/g, '')) {
        setError(model.name + ' 仅支持从本地导入原厂全量固件，请选择固件文件')
        return
      }
      const settings = {
        display_name: name.trim(),
        service,
        language: setup && service === 'enabled' ? language.trim() : null,
      }
      if (create) {
        await invoke('create_device', {
          progress: creation.begin(),
          instance,
          model: model.id,
          version,
          ota: ota.trim().replace(/^"|"$/g, '') || null,
          settings,
        })
      } else if (page === 'clone') {
        await invoke('clone_device', { instance: ctl.instance, destination: instance, name: name.trim() })
      } else if (page === 'reset') {
        warning = await invoke<string | null>('reset_device', { instance, ota: ota.trim().replace(/^"|"$/g, '') || null })
      } else if (config) {
        await invoke('configure', { instance, settings })
      } else await invoke('power', { instance, action: page })
      await ctl.refresh(instance, true)
      if (warning) ctl.fail('已重置，但清理旧文件失败 · ' + warning)
      onPage()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  const form = (children: ReactNode) => <fieldset disabled={busy || locked || !loaded}>{children}</fieldset>
  const dangerous = page === 'reset' || page === 'delete' || page === 'force'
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
          <h2>{(create || sdk) && busy ? '正在创建设备' : titles[page]}</h2>
          {(config || system) && <span className="config-name">{ctl.current?.display_name}</span>}
          <div className="spacer" />
          <button type="button" className="icon" disabled={busy} aria-label="关闭" onClick={() => onPage()}>
            <X />
          </button>
        </header>
        {(create || sdk) && ctl.catalogue.officialSupported && (
          <nav className="pref-tabs">
            <button type="button" aria-pressed={create} disabled={busy} onClick={() => onPage('new')}>真机固件模拟器</button>
            <button type="button" aria-pressed={sdk} disabled={busy} onClick={() => onPage('official')}>官方模拟器（不建议使用）</button>
          </nav>
        )}
        {settings && (
          <nav className="pref-tabs">
            {['外观与布局', '截图', '快捷键', '数据目录', '固件缓存', '更新'].map((item) => (
              <button
                type="button"
                key={item}
                disabled={busy}
                aria-pressed={section === item}
                onClick={() => setSection(item)}
              >
                {item}
              </button>
            ))}
          </nav>
        )}
        <div className={system ? 'dialog-content system-content' : 'dialog-content'}>
          <div key={settings ? section : page} className={system ? 'system-pane-wrap' : 'dialog-pane'}>
          {sdk && !busy && (
            <p>官方模拟器仅支持快应用，不支持 Canopus 和表盘。通用 SDK 镜像的系统接口和外设行为可能与目标机型不同，日常调试建议选择真机固件模拟器。</p>
          )}
          {sdk && (busy ? official.progress : form(official.fields()))}
          {settings && section === '数据目录' && <DataDirectory ctl={ctl} busy={busy} setBusy={setBusy} />}
          {settings && section === '固件缓存' && <FirmwareCache ctl={ctl} busy={busy} setBusy={setBusy} />}
          {settings && section === '更新' && <UpdateCheck busy={busy} setBusy={setBusy} />}
          {page === 'clone' && (
            <label className="field">
              <span>从「{ctl.current?.display_name}」复制存档，新设备名称</span>
              <input autoFocus value={name} disabled={busy} onChange={(e) => setEditedName(e.target.value)} required />
            </label>
          )}
          {page === 'reset' && <p>将清除「{name}」的应用、设置和存档，并使用当前版本的固件重新制备设备。此操作无法撤销。</p>}
          {page === 'reset' && form(firmwareFile)}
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
                label="显示原始画布"
                detail="查看屏幕轮廓外的像素，截图也会保留这些内容"
                value={prefs.raw}
                onChange={(raw) => change({ raw })}
              />
              <div className="switch-row">
                <span>
                  窗口布局<small>展开设备栏，恢复右侧栏和底栏的默认工具组</small>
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
              <div className="collapsible" data-open={!!prefs.screenshotDir} inert={!prefs.screenshotDir}>
                <div className="collapsible-inner">
                  <div className="row" style={{ marginBottom: 8 }}>
                    <input readOnly value={prefs.screenshotDir ?? ''} title={prefs.screenshotDir} />
                    <button type="button" className="outline" onClick={chooseFolder}>
                      <FolderOpen />
                      更改
                    </button>
                  </div>
                </div>
              </div>
              <small>保存 PNG 原尺寸画面，不包含表壳和调试标记。</small>
            </>
          )}
          {settings && section === '快捷键' && (
            <>
              <Switch
                label="启用桌面快捷键"
                detail="输入和终端中仍可用数字快捷键切换工具。"
                value={prefs.shortcuts}
                onChange={(shortcuts) => change({ shortcuts })}
              />
              <div className="shortcut-list" data-disabled={!prefs.shortcuts}>
                {[
                  ['截取屏幕', modifier, 'Shift', 'S'],
                  ['显示或隐藏设备栏', modifier, 'B'],
                  ['打开设置', modifier, ','],
                  ['显示或隐藏底栏', modifier, 'J'],
                  ['打开对应的调试工具', modifier, '1 – 9、0'],
                  ['定位当前工具的搜索框或文件路径', modifier, 'F'],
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
              </div>
            </>
          )}
          {system && (
            <DeviceSystem
              ctl={ctl}
              tools={ctl.status?.tools}
              languages={languages}
              busy={busy}
              setBusy={setBusy}
            />
          )}
          {create && busy && (
            <CreationView
              name={name.trim()}
              version={version}
              update={creation.update}
              source={creation.source}
            />
          )}
          {((create && !busy) || config) &&
            form(
              <>
                {create ? (
                  <>
                    <div className="field">
                      <span>设备型号</span>
                      <Picker
                        label="设备型号"
                        search="搜索设备型号"
                        value={model.variant?.primary}
                        options={choices.map((m) => {
                          const [w, h] = m.screen
                          const family = models.filter((v) => v.variant?.primary === m.id)
                          return {
                            value: m.id,
                            label: m.name + (m.experimental ? '（实验）' : ''),
                            detail: `${w} × ${h} · ${canopusSupport(family)}`,
                            icon: (
                              <span
                                aria-hidden
                                className={'glyph ' + (w === h ? 'round' : h > w * 2 ? 'band' : 'rect')}
                              />
                            ),
                          }
                        })}
                        onChange={selectBoard}
                      />
                    </div>
                    {visibleVariants.length > 1 && (
                      <div className="field inline">
                        <span>设备版本</span>
                        <Picker
                          label="设备版本"
                          value={model.id}
                          options={visibleVariants.map((m) => ({
                            value: m.id,
                            label: m.variant!.label,
                            detail: (m.experimental ? '实验性支持 · ' : '') + canopusSupport([m]),
                          }))}
                          onChange={selectBoard}
                        />
                      </div>
                    )}
                    <div className="field inline">
                      <span>固件版本</span>
                      <Picker
                        label="固件版本"
                        className="firmware-picker"
                        value={version}
                        options={model.versions.map((v) => ({
                          value: v,
                          label: v + (model.canopusVersions.includes(v) ? ' · 支持 Canopus' : ' · 不支持 Canopus'),
                        }))}
                        disabled={model.versions.length === 1}
                        onChange={(v) => {
                          setVersion(v)
                          setOta('')
                        }}
                      />
                    </div>
                  </>
                ) : (
                  <div className="device-info">
                    {model.name} · {ctl.current?.version}
                    <small>
                      {locked
                        ? '关机后可修改实例配置。运行中的系统偏好可在「设备系统设置」修改。'
                        : '实例配置在下次开机时生效。'}
                    </small>
                  </div>
                )}
                {model.quickAppNotes?.[create ? version : ctl.current?.version ?? ''] && (
                  <small className="device-info">
                    {model.quickAppNotes[create ? version : ctl.current?.version ?? '']}
                  </small>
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
                {create && localOnly && firmwareFile}
                <div className="advanced-section">
                  <button
                    type="button"
                    className="advanced-toggle"
                    aria-expanded={advancedOpen}
                    onClick={() => setAdvancedOpen((v) => !v)}
                  >
                    <span>高级选项</span>
                    <ChevronDown />
                  </button>
                  <div className="collapsible" data-open={advancedOpen} inert={!advancedOpen}>
                    <div className="collapsible-inner">
                      <div className="advanced-card">
                        {create && variants.some((m) => m.variant?.advanced) && (
                          <div className="adv-item">
                            <Switch
                              label="显示特殊版本"
                              detail="在设备版本中显示更多地区版和限定版。"
                              value={showExtra}
                              onChange={(show) => {
                                setShowExtra(show)
                                if (!show && model.variant?.advanced) selectBoard(model.variant.primary)
                              }}
                            />
                          </div>
                        )}
                        {create && !localOnly && (
                          <div className="adv-item">{firmwareFile}</div>
                        )}
                        <div className="adv-item">
                          <div className="field inline">
                            <span>
                              设备端调试工具
                              <small>系统设置、终端、文件与数据管理需要启用</small>
                            </span>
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
                        </div>
                        <div className="collapsible" data-open={service === 'enabled'} inert={service !== 'enabled'}>
                          <div className="collapsible-inner">
                            <div className="adv-item">
                              <Switch
                                label="自动初始化"
                                detail="首次开机时确认虚拟配对、跳过教程并设置初始语言"
                                value={setup}
                                onChange={setSetup}
                              />
                            </div>
                            <div className="collapsible" data-open={service === 'enabled' && setup} inert={!(service === 'enabled' && setup)}>
                              <div className="collapsible-inner">
                                <div className="adv-item">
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
                                  {!languages.has(language) && (
                                    <label className="field inline adv-sub">
                                      <span>语言代码</span>
                                      <input
                                        value={language}
                                        placeholder="例如 es_ES"
                                        required={service === 'enabled' && setup}
                                        onChange={(e) => setLanguage(e.target.value)}
                                      />
                                    </label>
                                  )}
                                </div>
                              </div>
                            </div>
                          </div>
                        </div>
                      </div>
                    </div>
                  </div>
                </div>
              </>,
            )}
          {page === 'delete' && <p>确定删除「{name}」和它的全部存档？此操作无法撤销。</p>}
          {page === 'force' && <p>强制结束「{name}」可能导致未保存的数据丢失。</p>}
          {page === 'restart' && <p>重启「{name}」将断开当前调试会话。</p>}
          {error && <div className="error-line">{error}</div>}
          {busy && !system && !create && (
            <div className="progress">
              <i />
              正在处理…
            </div>
          )}
          </div>
        </div>
        {!(create && busy) && (
          <footer>
            <div className="spacer" />
            {!settings && !locked && !system && (
              <button type="button" disabled={busy} onClick={() => onPage()}>
                取消
              </button>
            )}
            <button
              type={system ? 'button' : 'submit'}
              onClick={system ? () => onPage() : undefined}
              className={dangerous ? 'destructive' : 'primary'}
              disabled={busy || (sdk && !official.ready) || (!system && (!loaded || ((create || config || page === 'clone') && !name.trim())))}
            >
              {settings || locked || system ? '完成' : create || sdk ? '创建设备' : config ? '保存' : titles[page]}
            </button>
          </footer>
        )}
      </form>
    </dialog>
  )
}
