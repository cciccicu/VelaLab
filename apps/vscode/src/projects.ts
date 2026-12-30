import * as vscode from 'vscode'
import * as path from 'node:path'
import { ResponseError } from 'vscode-jsonrpc/node'
import { Artifact, BuildSettings, Kind, kinds, Project, Target, Template, ToolSelection } from './api'
import { Client } from './client'
import { choose, folder, progress } from './ui'

export const entries =
  '{velalab.json,manifest.json,app.ux,*.vwf,*.fprj,manifest.xml,wfDef.json,Canopus.toml,Canopus.*.toml}'
const relative = (file: string) => vscode.workspace.asRelativePath(file)
const isEntry = (file: string) =>
  /^(.*\.(vwf|fprj)|Canopus(\..+)?\.toml|manifest\.(xml|json)|wfDef\.json)$/i.test(path.basename(file))
const inRoot = (root: string, file: string) => {
  const rel = path.relative(root, file)
  return !path.isAbsolute(rel) && rel !== '..' && !rel.startsWith('..' + path.sep)
}

export function projectName(p: Project) {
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

export class Projects {
  items: Project[] = []
  private scanId = 0
  private explicit?: string

  constructor(
    private client: Client,
    private state: vscode.Memento,
    private changed: () => void,
  ) {
    this.explicit = state.get<string>('project')
  }

  async refresh() {
    const id = ++this.scanId
    const roots = (vscode.workspace.workspaceFolders ?? []).map((f) => f.uri.fsPath)
    const next = roots.length ? await this.client.call('project/discover', { roots }) : []
    if (id === this.scanId) {
      this.items = next
      this.changed()
    }
  }

  // The input file wins. If multiple entries share a directory, don't guess
  // which sibling owns an asset or a script.
  private candidates(uri = vscode.window.activeTextEditor?.document.uri) {
    if (!uri || uri.scheme !== 'file') return this.items
    const file = uri.fsPath
    const exact = this.items.find((p) => path.relative(p.entry, file) === '')
    if (exact) return [exact]
    const matches = this.items.filter((p) => inRoot(p.root, file))
    if (!matches.length) return []
    // Discovery skips malformed manifests. Never treat an invalid entry as
    // a resource of another project. AOD FPRJ pages belong to their parent.
    if (isEntry(file)) {
      if (/\.fprj$/i.test(file) && path.basename(path.dirname(file)).toLowerCase() === 'aod') {
        return matches.filter(
          (p) => /\.fprj$/i.test(p.entry) && path.relative(p.root, path.dirname(path.dirname(file))) === '',
        )
      }
      return []
    }
    const depth = Math.max(...matches.map((p) => p.root.length))
    const nearest = matches.filter((p) => p.root.length === depth)
    const source = nearest.filter((p) => inRoot(path.dirname(p.entry), file))
    return source.length ? source : nearest
  }

  current(uri?: vscode.Uri) {
    const choices = this.candidates(uri)
    return choices.length === 1 ? choices[0] : choices.find((p) => p.entry === this.explicit)
  }

  async pick(all = false, uri = vscode.window.activeTextEditor?.document.uri): Promise<Project> {
    if (!this.items.length) await this.refresh()
    const matching = this.candidates(uri)
    if (
      !all &&
      !matching.length &&
      uri?.scheme === 'file' &&
      isEntry(uri.fsPath) &&
      vscode.workspace.getWorkspaceFolder(uri)
    ) {
      const [entry] = await this.client.call('project/discover', { roots: [uri.fsPath] })
      if (!entry) throw new Error('无法识别工程入口 ' + uri.fsPath)
      return entry
    }
    const items = all || !matching.length ? this.items : matching
    if (!items.length) throw new Error('工作区没有可用的 Vela 工程，请打开工程目录或新建工程。')
    const current = this.current(uri)
    if (!all && current) return current
    const item = await choose(
      vscode.window.showQuickPick(
        items.map((p) => ({
          label: projectName(p),
          description: kinds[p.kind],
          detail: relative(p.entry),
          project: p,
        })),
        { title: '选择工程入口', matchOnDetail: true },
      ),
    )
    await this.select(item.project, all)
    return item.project
  }

  async select(p: Project, open = true) {
    this.explicit = p.entry
    await this.state.update('project', p.entry)
    if (open) await vscode.window.showTextDocument(vscode.Uri.file(p.entry), { preview: false })
    this.changed()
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

  async tools(p: Project) {
    return this.prepare({ entry: p.entry, kind: this.settings(p).compiler }, true)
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
    if (!vscode.workspace.getWorkspaceFolder(uri)) {
      const answer = await vscode.window.showInformationMessage('工程已创建于 ' + uri.fsPath, '在新窗口打开')
      if (answer) await vscode.commands.executeCommand('vscode.openFolder', uri, true)
      return
    }
    await this.refresh()
    await this.select(project)
  }

  async build(p: Project, release = false): Promise<Artifact> {
    const documents = vscode.workspace.textDocuments.filter(
      (d) =>
        d.isDirty &&
        d.uri.scheme === 'file' &&
        (path.relative(p.entry, d.uri.fsPath) === '' ||
          this.candidates(d.uri).some((item) => item.entry === p.entry)),
    )
    for (const doc of documents) if (!(await doc.save())) throw new Error('无法保存 ' + doc.fileName)
    const out = this.client.output
    out.show(true)
    out.appendLine('\n› ' + (release ? '发布构建' : '构建') + ' · ' + relative(p.entry))
    // A missing choice is resolved before the compiler runs. No rebuild on compiler failure.
    const options = { ...this.settings(p) }
    if (p.kind === 'watchface' && !/\.fprj$/i.test(p.entry) && !options.target && !p.target) {
      options.target = await selectTarget(await this.client.call('project/targets', { entry: p.entry }))
      await this.update(p, options)
    }
    while (true) {
      try {
        const items = await progress(
          '构建 ' + projectName(p),
          (token) => this.client.call('project/build', { entry: p.entry, release, ...options }, token),
          true,
        )
        const artifact =
          items.length === 1
            ? items[0]
            : (
                await choose(
                  vscode.window.showQuickPick(
                    items.map((item) => ({ label: item.path, item })),
                    { title: '选择本次构建产物' },
                  ),
                )
              ).item
        out.appendLine('\n构建完成 · ' + artifact.path)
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
