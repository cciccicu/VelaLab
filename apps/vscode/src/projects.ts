import * as vscode from 'vscode'
import * as path from 'node:path'
import { ResponseError } from 'vscode-jsonrpc/node'
import { Artifact, BuildSettings, Kind, kinds, Project, Target, Template, ToolSelection } from './api'
import { Client } from './client'
import { choose, folder, progress } from './ui'

const relative = (file: string) => vscode.workspace.asRelativePath(file)
const isEntry = (file: string) =>
  /^(.*\.(vwf|fprj)|Canopus(\..+)?\.toml|manifest\.(xml|json)|wfDef\.json)$/i.test(path.basename(file))
export function projectName(p: Project) {
  if (p.kind === 'canopus') {
    const variant = /^Canopus\.(.+)\.toml$/.exec(path.basename(p.entry))
    if (variant) return path.basename(p.root) + ' · ' + variant[1]
  }
  return p.kind === 'watchface' && !/\.(json|xml)$/i.test(p.entry)
    ? path.parse(p.entry).name
    : path.basename(p.root)
}

async function watchId(value?: string) {
  return (
    (await choose(
      vscode.window.showInputBox({
        title: '表盘 ID',
        value,
        prompt: '输入 1 至 12 位数字，留空使用默认值',
        validateInput: (s) => (!s || /^\d{1,12}$/.test(s) ? undefined : '请输入 1 至 12 位数字'),
      }),
    )) || undefined
  )
}

async function selectTarget(items: Target[], extra?: string) {
  const list = items.map((t) => ({
    label: t.name,
    description: t.name === t.id ? t.detail : t.id + ' · ' + t.detail,
    id: t.id,
  }))
  if (extra) list.unshift({ label: extra, description: '', id: '' })
  if (!list.length) throw new Error('没有可用的构建目标')
  return (
    (await choose(vscode.window.showQuickPick(list, { title: '选择构建目标', matchOnDescription: true })))
      .id || undefined
  )
}

export class WorkspaceProject {
  private entries: Project[] = []
  private checked?: Project

  constructor(
    private client: Client,
    private state: vscode.Memento,
    private changed: () => void,
  ) {}

  get folder() {
    const folders = vscode.workspace.workspaceFolders
    return folders?.length === 1 ? folders[0] : undefined
  }

  clear() {
    this.entries = []
    this.checked = undefined
  }

  async refresh() {
    const root = this.folder?.uri.fsPath
    this.clear()
    // A later refresh replaces the array before an older reply can populate it.
    try {
      if (root) this.entries.push(...(await this.client.call('project/entries', { root })))
    } finally {
      this.changed()
    }
  }

  private belongsTo(p: Project, uri: vscode.Uri) {
    const folder = this.folder
    if (!folder || vscode.workspace.getWorkspaceFolder(uri)?.uri.fsPath !== folder.uri.fsPath) return false
    const file = uri.fsPath
    if (path.relative(p.entry, file) === '') return true
    const rel = path.relative(folder.uri.fsPath, file).split(path.sep).join('/')
    if (/^AOD\/[^/]+\.fprj$/i.test(rel)) return /\.fprj$/i.test(p.entry)
    return !isEntry(file) && !(path.basename(file) === 'velalab.json' && rel !== 'velalab.json')
  }

  current(uri = vscode.window.activeTextEditor?.document.uri) {
    const matches = uri?.scheme === 'file' ? this.entries.filter((p) => this.belongsTo(p, uri)) : this.entries
    return matches.length === 1 ? matches[0] : undefined
  }

  async resolve(uri?: vscode.Uri): Promise<Project> {
    if (!this.folder) throw new Error('请在单独的 VS Code 窗口中打开工程根目录。')
    if (!this.entries.length) await this.refresh()
    const p = this.current(uri)
    if (p) return p
    if (!this.entries.length) throw new Error('当前文件夹中没有识别到 Vela 工程，请打开工程根目录。')
    throw new Error('请在编辑器中打开要构建的工程入口文件。')
  }

  async canopusProject() {
    const p = await this.resolve()
    if (p.kind !== 'canopus') throw new Error('请打开 Canopus 工程根目录。')
    await this.save(p)
    return { path: p.entry, target: this.settings(p).target }
  }

  settings(p: Project) {
    return this.state.get<BuildSettings>('build:' + p.entry, {})
  }

  summary(p: Project) {
    const settings = this.settings(p)
    return [settings.target || p.target, settings.compiler && 'EasyFace', settings.id && 'ID ' + settings.id]
      .filter(Boolean)
      .join(' · ')
  }

  private async update(p: Project, change: BuildSettings) {
    await this.state.update('build:' + p.entry, { ...this.settings(p), ...change })
    this.changed()
  }

  async configure(p: Project) {
    if (p.kind === 'quickapp') return this.tools(p)
    const conf = this.settings(p)
    const options = [
      { label: '构建目标', description: conf.target ?? p.target ?? '按工程决定', key: 'target' },
    ]
    if (p.kind === 'watchface') {
      options.push({ label: '表盘 ID', description: conf.id ?? '使用工程设置', key: 'id' })
      if (/\.fprj$/i.test(p.entry))
        options.push({ label: '编译器', description: conf.compiler ? 'EasyFace' : '内置', key: 'compiler' })
    }
    options.push({ label: '恢复工程默认值', description: '清除工作区选择', key: 'reset' })
    const option = await choose(
      vscode.window.showQuickPick(options, { title: projectName(p) + ' · 构建选项（仅当前工作区）' }),
    )
    switch (option.key) {
      case 'target': {
        const items = await this.client.call('project/targets', { entry: p.entry })
        await this.update(p, { target: await selectTarget(items, '使用工程默认值') })
        break
      }
      case 'id':
        await this.update(p, { id: await watchId(conf.id) })
        break
      case 'compiler': {
        const tool = await choose(
          vscode.window.showQuickPick(['内置', 'EasyFace'], { title: '选择 FPRJ 编译器' }),
        )
        await this.update(p, { compiler: tool === 'EasyFace' ? 'easyface' : undefined })
        break
      }
      case 'reset':
        await this.state.update('build:' + p.entry, undefined)
        this.changed()
    }
  }

  async tools(p: Project, show = true) {
    const compiler = this.settings(p).compiler
    await this.prepare({ entry: p.entry, kind: compiler }, show)
    if (p.kind !== 'watchface' || compiler) this.checked = p
  }

  private async prepare(selection: ToolSelection, show = false) {
    const check = await progress('检查工具链', () => this.client.call('project/check', selection))
    const source = { builtin: '内置', managed: '受管', external: '外部', custom: '自定义命令' }[check.source]
    const name = check.kind + (check.version ? ' ' + check.version : '') + ' · ' + source
    this.client.output.appendLine([name, check.path, ...check.missing].filter(Boolean).join('\n'))
    if (check.ready) {
      if (show)
        void vscode.window.showInformationMessage('工具链已就绪 · ' + name, '查看详情').then((answer) => {
          if (answer) this.client.output.show(true)
        })
      return
    }
    this.client.output.show(true)
    if ((check.source === 'external' && check.kind !== 'canopus') || check.source === 'custom')
      throw new Error(check.missing.join('\n') || '请检查自定义工具链配置')
    const easy = selection.kind === 'easyface'
    const action = easy ? '从本地导入' : '安装所需工具'
    await choose(vscode.window.showWarningMessage(name + ' 未就绪。' + check.missing.join('，'), action))
    const from = easy ? (await folder('选择包含 Compiler.exe 的 EasyFace 目录')).fsPath : undefined
    const result = await progress(action, () =>
      this.client.call('project/installTools', { ...selection, from }),
    )
    if (!result.ready) throw new Error(result.missing.join('\n') || '工具链仍未就绪')
    this.client.output.appendLine(result.kind + ' 已就绪 · ' + (result.path ?? result.source))
    if (show) void vscode.window.showInformationMessage('工具链已就绪 · ' + result.kind)
  }

  async create() {
    const kind = (
      await choose(
        vscode.window.showQuickPick(
          (Object.keys(kinds) as Kind[]).map((type) => ({ label: kinds[type], type })),
          { title: '新建 Vela 工程' },
        ),
      )
    ).type
    const uri = await folder('选择工程目录，文件将直接写入此目录')
    const id =
      kind === 'watchface'
        ? await watchId()
        : (
            await choose(
              vscode.window.showInputBox({
                title: kind === 'quickapp' ? '快应用包名' : '模块 ID',
                prompt:
                  kind === 'quickapp'
                    ? '例如 com.example.myapp，留空按目录名生成'
                    : '小写字母开头，至多 16 个字符，留空按目录名生成',
              }),
            )
          ).trim() || undefined
    let template: Template | undefined
    let target: string | undefined
    if (kind === 'canopus') {
      template = (await choose(
        vscode.window.showQuickPick(['c', 'rust', 'c-ui', 'rust-ui'], { title: '选择模块模板' }),
      )) as Template
      await this.prepare({ kind, language: template.startsWith('rust') ? 'rust' : 'c' })
    }
    if (kind !== 'quickapp') {
      const targets = await this.client.call('project/targets', { kind })
      target = await selectTarget(targets, kind === 'canopus' ? '跨目标模块（构建时选择）' : undefined)
    }
    const project = await this.client.call('project/init', { root: uri.fsPath, kind, id, template, target })
    if (!this.folder || path.relative(this.folder.uri.fsPath, uri.fsPath) !== '') {
      await vscode.commands.executeCommand('vscode.openFolder', uri, !!vscode.workspace.workspaceFolders?.length)
      return
    }
    await this.refresh()
    await vscode.window.showTextDocument(vscode.Uri.file(project.entry), { preview: false })
  }

  private async save(p: Project) {
    const documents = vscode.workspace.textDocuments.filter(
      (d) => d.isDirty && d.uri.scheme === 'file' && this.belongsTo(p, d.uri),
    )
    for (const doc of documents) if (!(await doc.save())) throw new Error('无法保存 ' + doc.fileName)
  }

  async build(p: Project, release = false): Promise<Artifact> {
    await this.save(p)
    const out = this.client.output
    this.client.clearBuildDiagnostics(p.entry)
    const title = release ? '构建发布版快应用' : '构建 ' + kinds[p.kind]
    out.appendLine('\n› ' + title + ' · ' + relative(p.entry))
    // A missing choice is resolved before the compiler runs. No rebuild on compiler failure.
    const options = { ...this.settings(p) }
    if (this.checked !== p && (p.kind !== 'watchface' || options.compiler)) await this.tools(p, false)
    if (p.kind === 'watchface' && !/\.fprj$/i.test(p.entry) && !options.target && !p.target) {
      options.target = await selectTarget(await this.client.call('project/targets', { entry: p.entry }))
      await this.update(p, options)
    }
    while (true) {
      try {
        const start = Date.now()
        const items = await progress(
          [title, projectName(p), this.summary(p)].filter(Boolean).join(' · '),
          async (token) => {
            const artifacts = await this.client.call('project/build', { entry: p.entry, release, ...options }, token)
            if (token.isCancellationRequested) throw new vscode.CancellationError()
            return artifacts
          },
          true,
        )
        if (!items.length) throw new Error('构建未返回可用产物')
        out.appendLine('\n构建完成 · ' + ((Date.now() - start) / 1000).toFixed(1) + ' 秒')
        for (const item of items) out.appendLine([item.target, item.path].filter(Boolean).join(' · '))
        const artifact =
          items.length === 1
            ? items[0]
            : (
                await choose(
                  vscode.window.showQuickPick(
                    items.map((item) => ({
                      label: path.basename(item.path), description: item.target ?? undefined,
                      detail: relative(item.path), item,
                    })),
                    { title: '选择本次构建产物', matchOnDescription: true, matchOnDetail: true },
                  ),
                )
              ).item
        return artifact
      } catch (e) {
        if (!(e instanceof ResponseError)) throw e
        if (e.data?.missing === 'id' && !options.id) {
          options.id = await watchId()
          if (!options.id) throw new vscode.CancellationError()
        } else if (e.data?.missing === 'target' && !options.target) {
          options.target = await choose(
            vscode.window.showQuickPick(e.data.targets as string[], { title: '选择固件目标' }),
          )
        } else throw e
        await this.update(p, options)
      }
    }
  }
}
