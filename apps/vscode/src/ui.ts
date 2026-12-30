import * as vscode from 'vscode'

export async function choose<T>(result: Thenable<T | undefined>): Promise<T> {
  const value = await result
  if (value === undefined) throw new vscode.CancellationError()
  return value
}

export async function folder(title: string) {
  const [uri] = await choose(
    vscode.window.showOpenDialog({
      title,
      openLabel: '选择此目录',
      canSelectFolders: true,
      canSelectFiles: false,
    }),
  )
  return uri
}

export function progress<T>(
  title: string,
  task: (token: vscode.CancellationToken, status: vscode.Progress<{ message: string }>) => Promise<T>,
  cancellable = false,
) {
  return vscode.window.withProgress(
    { title: 'VelaLab · ' + title, location: vscode.ProgressLocation.Notification, cancellable },
    (status, token) => task(token, status),
  )
}

export class List<T> implements vscode.TreeDataProvider<T> {
  private readonly changed = new vscode.EventEmitter<void>()
  readonly onDidChangeTreeData = this.changed.event

  constructor(
    readonly getChildren: () => T[],
    readonly getTreeItem: (element: T) => vscode.TreeItem,
  ) {}

  refresh() {
    this.changed.fire()
  }

  dispose() {
    this.changed.dispose()
  }
}
