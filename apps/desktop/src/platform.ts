const mac = navigator.platform.startsWith('Mac')
export const modifier = mac ? '⌘' : 'Ctrl'
export const modified = (event: Pick<KeyboardEvent, 'ctrlKey' | 'metaKey'>) =>
  mac ? event.metaKey : event.ctrlKey

// Wry forwards GTK widget coordinates and AppKit points unchanged. Only
// WebView2 reports physical pixels, even though Tauri labels all three as such.
export const dropScale = () => navigator.platform.startsWith('Win') ? devicePixelRatio : 1
