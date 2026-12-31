import * as vscode from 'vscode'
import { basename, posix } from 'node:path'
import { homedir } from 'node:os'
import type { Session } from './api'
import { choose, progress } from './ui'
import type { Workbench } from './workbench'
import { message } from './client'

type Entry = { name: string; kind: number }
type FileTarget = Session | { id: string; session?: undefined }
type Item = { path: string; directory: boolean; ref: FileTarget }
type FileRequest =
  | { op: 'list' | 'stat' | 'remove' | 'mkdir' }
  | { op: 'rename'; target: string }
  | { op: 'put'; local: string; replace: boolean }
  | { op: 'get'; local: string }
  | { op: 'app_directories' | 'clear'; package: string }
  | { op: 'export' | 'import'; package: string; local: string }

export type FileMethods = {
  'device/offlineFiles': [{ id: string; path: string; request: FileRequest }, unknown]
  'device/files': [Session & { path: string; request: FileRequest }, unknown]
}

async function save(name: string) {
  return (await choose(vscode.window.showSaveDialog({ defaultUri: vscode.Uri.file(homedir() + '/' + name) })))
    .fsPath
}
async function confirm(verb: string, detail: string) {
  await choose(vscode.window.showWarningMessage(verb + '？', { modal: true, detail }, verb))
}

export function registerFiles(w: Workbench) {
  const changed = new vscode.EventEmitter<void>()
  let root = '/'
  let bound: string | undefined
  function current(): FileTarget | undefined {
    const selection = w.current
    if (!selection) return
    const { state, ref, device } = selection
    if (state.official) return undefined
    if (!state.running) return { id: device.id }
    if (state.ready && state.tools && !state.paused) return ref
  }
  function matches(ref: FileTarget) {
    const bound = current()
    return bound?.id === ref.id && bound.session === ref.session
  }
  function check(ref: FileTarget) {
    if (!matches(ref)) throw new Error('设备会话已变化，请重新选择。')
  }
  async function call<T = void>(ref: FileTarget, path: string, request: FileRequest) {
    check(ref)
    if (!ref.session) return await w.client.call('device/offlineFiles', { id: ref.id, path, request }) as T
    return await w.client.call('device/files', { ...ref, path, request }) as T
  }
  const view = vscode.window.createTreeView<Item>('velalab.files', {
    treeDataProvider: {
      onDidChangeTreeData: changed.event,
      getTreeItem(item) {
        const node = new vscode.TreeItem(
          posix.basename(item.path),
          item.directory ? vscode.TreeItemCollapsibleState.Collapsed : vscode.TreeItemCollapsibleState.None,
        )
        node.id = item.path
        node.tooltip = item.path
        node.iconPath = new vscode.ThemeIcon(item.directory ? 'folder' : 'file')
        node.contextValue = item.directory ? 'directory' : 'file'
        return node
      },
      async getChildren(item) {
        const ref = item?.ref ?? current()
        if (!ref) return []
        const parent = item?.path ?? root
        try {
          const entries = await call<Entry[]>(ref, parent, { op: 'list' })
          if (!matches(ref) || (!item && parent !== root)) return []
          if (!item) view.message = entries.length ? undefined : '当前目录为空'
          return entries.map(({ name, kind }) => ({
            ref,
            path: posix.join(parent, name),
            directory: kind === 4,
          }))
        } catch (error) {
          if (matches(ref)) {
            if (!item) view.message = message(error)
            else void vscode.window.showErrorMessage(message(error))
          }
          return []
        }
      },
    },
  })
  function browse(path: string) {
    root = posix.resolve('/', path)
    view.description = (w.current && !w.current.state.running ? '离线 · /data ' : '') + root
    view.message = undefined
    changed.fire()
  }
  function sync() {
    const s = w.current?.state
    const next = [w.device?.id, s?.session, s?.generation, s?.running, s?.paused, s?.ready, s?.tools, w.error].join('/')
    if (next === bound) return
    bound = next
    browse('/')
    view.message =
      w.error ||
      (!w.device
        ? '请选择设备'
        : !s
          ? '正在连接…'
          : s.official ? '文件浏览仅适用于真机固件。可使用 NSH 终端。'
          : !s.running
            ? undefined
            : s.paused ? '设备已暂停'
            : !s.ready
              ? '设备启动中'
              : !s.tools
                ? '需要启用设备端调试工具'
                : undefined)
  }
  function target(item?: Item) {
    const ref = item?.ref ?? current()
    if (!ref)
      throw new Error('请先连接已启用调试工具的设备。')
    check(ref)
    return { ref, dir: item?.directory ? item.path : item ? posix.dirname(item.path) : root }
  }
  w.register('files.refresh', () => changed.fire())
  w.register('files.up', () => browse(posix.dirname(root)))
  w.register<Item>('files.open', async (item) => {
    const { ref } = target(item)
    const path =
      item?.path ?? (await choose(vscode.window.showInputBox({ title: '打开设备目录', value: root })))
    check(ref)
    if (path) browse(path)
  })
  w.register<Item>('files.copy', (item) => vscode.env.clipboard.writeText(item?.path ?? root))
  w.register<Item>('files.stat', async (item) => {
    if (!item) return
    const stat = await call<{ size: number; mode: number; mtime: number }>(item.ref, item.path, {
      op: 'stat',
    })
    void vscode.window.showInformationMessage(item.path, {
      modal: true,
      detail: [
        stat.size.toLocaleString() + ' 字节',
        ...(item.ref.session ? [
          '权限 ' + (stat.mode & 511).toString(8),
          '修改时间 ' + new Date(stat.mtime * 1000).toLocaleString(),
        ] : ['离线 · /data 数据卷']),
      ].join('\n'),
    })
  })
  w.register<Item>('files.download', async (item) => {
    if (!item) return
    const local = await save(posix.basename(item.path))
    await progress('下载 ' + item.path, () => call(item.ref, item.path, { op: 'get', local }))
    vscode.window.setStatusBarMessage('已保存至 ' + local, 4000)
  })
  w.register<Item>('files.upload', async (item) => {
    const { ref, dir } = target(item)
    const [uri] = await choose(vscode.window.showOpenDialog({ title: '上传到 ' + dir, canSelectMany: false }))
    const path = posix.join(dir, basename(uri.fsPath))
    const entries = await call<Entry[]>(ref, dir, { op: 'list' })
    const replace = entries.some((e) => e.name === basename(uri.fsPath))
    if (replace) await confirm('替换设备上的同名文件', path)
    await progress('上传 ' + path, () => call(ref, path, { op: 'put', local: uri.fsPath, replace }))
    changed.fire()
  })
  w.register<Item>('files.mkdir', async (item) => {
    const { ref, dir } = target(item)
    const name = await choose(vscode.window.showInputBox({ title: '在 ' + dir + ' 新建目录' }))
    if (!name) return
    await call(ref, posix.resolve(dir, name), { op: 'mkdir' })
    changed.fire()
  })
  w.register<Item>('files.rename', async (item) => {
    if (!item) return
    const name = await choose(
      vscode.window.showInputBox({ title: '重命名或移动，支持绝对路径', value: posix.basename(item.path) }),
    )
    if (!name) return
    await call(item.ref, item.path, { op: 'rename', target: posix.resolve(posix.dirname(item.path), name) })
    changed.fire()
  })
  w.register<Item>('files.remove', async (item) => {
    if (!item) return
    await confirm('删除设备上的' + (item.directory ? '目录' : '文件'), item.path)
    await call(item.ref, item.path, { op: 'remove' })
    changed.fire()
  })
  w.context.subscriptions.push(view, changed, w.onChange(sync))
  sync()

  return async (ref: Session, app: string, action: 'directories' | 'import' | 'export' | 'clear') => {
    if (action === 'directories') {
      const paths = await call<{ program: string; directories: string[] }>(ref, '/', {
        op: 'app_directories',
        package: app,
      })
      const selected = await choose(
        vscode.window.showQuickPick([paths.program, ...paths.directories], {
          title: '打开应用目录 · ' + app,
        }),
      )
      check(ref)
      browse(selected)
      await vscode.commands.executeCommand('velalab.files.focus')
      return
    }
    if (action === 'clear') {
      await confirm('清空应用数据', app)
      await call(ref, '/', { op: 'clear', package: app })
    } else {
      const local =
        action === 'export'
          ? await save(app + '.zip')
          : (await choose(vscode.window.showOpenDialog({ filters: { 应用数据: ['zip'] } })))[0].fsPath
      if (action === 'import') await confirm('导入应用数据', app + '\n' + local)
      await progress(action === 'export' ? '导出应用数据' : '导入应用数据', () =>
        call(ref, '/', { op: action, package: app, local }),
      )
    }
    changed.fire()
    vscode.window.setStatusBarMessage(
      app + ' · 已' + { clear: '清空', export: '导出', import: '导入' }[action] + '应用数据',
      4000,
    )
  }
}
