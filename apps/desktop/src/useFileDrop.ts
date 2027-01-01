import { useEffect, useEffectEvent, useRef, useState } from 'react'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { dropScale } from './platform'

// Only the region under the pointer accepts a file, so device installation
// and file uploads stay separate.
export function useFileDrop(active: boolean, accept: (path: string) => void, fail: (error: string) => void) {
  const panel = useRef<HTMLElement>(null)
  const [over, setOver] = useState(false)
  const failed = useEffectEvent((error: unknown) => fail(String(error)))
  const onDrop = useEffectEvent(accept)
  useEffect(() => {
    if (!active) return
    let live = true
    const subscription = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (!live) return
      if (payload.type === 'leave') return setOver(false)
      const { x, y } = payload.position
      const scale = dropScale()
      const target = document.elementFromPoint(x / scale, y / scale)
      const inside = !!panel.current?.contains(target)
      setOver(inside && payload.type !== 'drop')
      if (inside && payload.type === 'drop') {
        if (payload.paths.length !== 1) return failed('请每次拖入一个文件')
        onDrop(payload.paths[0])
      }
    })
    subscription.catch((error) => {
      if (live) failed(error)
    })
    return () => {
      live = false
      setOver(false)
      void subscription.then(
        (unlisten) => unlisten(),
        () => {},
      )
    }
  }, [active])
  return { ref: panel, 'data-dragging': over }
}
