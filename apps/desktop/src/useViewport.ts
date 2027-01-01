import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent } from 'react'
import { modified } from './platform'

type Camera = { zoom: number | null; x: number; y: number }
const center: Camera = { zoom: null, x: 0, y: 0 }
const clamp = (n: number, limit: number) => Math.max(-limit, Math.min(n, limit))

// Store offsets in device pixels so resizing a tool group doesn't change zoom.
export function useViewport(instance: string, width: number, height: number) {
  const key = 'viewport/' + instance
  const view = useRef<HTMLDivElement>(null)
  const [camera, setCamera] = useState<Camera>(
    () => JSON.parse(localStorage.getItem(key) ?? 'null') ?? center,
  )
  const [size, setSize] = useState({ w: 0, h: 0 })
  const [pan, setPan] = useState<{ pointer: number; x: number; y: number }>()
  const fit = Math.min(size.w / width, size.h / height) || 1
  const scale = camera.zoom ?? fit
  const x = clamp(camera.x * scale, Math.max(0, (width * scale - size.w) / 2))
  const y = clamp(camera.y * scale, Math.max(0, (height * scale - size.h) / 2))
  useLayoutEffect(() => {
    const observer = new ResizeObserver(([{ contentRect: r }]) => setSize({ w: r.width, h: r.height }))
    observer.observe(view.current!)
    return () => observer.disconnect()
  }, [])
  useEffect(() => {
    if (!pan) localStorage.setItem(key, JSON.stringify(camera))
  }, [key, camera, pan])

  function adjust(factor: number, dx = 0, dy = 0) {
    const zoom = Math.max(0.1, Math.min(8, scale * factor))
    setCamera({
      zoom,
      x: x / scale + dx * (1 / zoom - 1 / scale),
      y: y / scale + dy * (1 / zoom - 1 / scale),
    })
  }
  useLayoutEffect(() => {
    const el = view.current!
    const wheel = (e: WheelEvent) => {
      if (!modified(e)) return
      e.preventDefault()
      const r = el.getBoundingClientRect()
      adjust(1.2 ** -Math.sign(e.deltaY), e.clientX - r.left - r.width / 2, e.clientY - r.top - r.height / 2)
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  }, [scale, x, y])

  return {
    scale,
    adjust,
    auto: camera.zoom === null,
    reset: (zoom: number | null) => setCamera({ ...center, zoom }),
    transform: 'translate(' + x + 'px,' + y + 'px)',
    frame: {
      ref: view,
      className: 'stage-frame' + (pan ? ' panning' : ''),
      onPointerDownCapture(e: PointerEvent) {
        if (e.button !== 1 && !(e.button === 0 && modified(e))) return
        e.preventDefault()
        e.stopPropagation()
        e.currentTarget.setPointerCapture(e.pointerId)
        setPan({ pointer: e.pointerId, x: e.clientX - x, y: e.clientY - y })
      },
      onPointerMove(e: PointerEvent) {
        if (pan?.pointer === e.pointerId)
          setCamera({ zoom: scale, x: (e.clientX - pan.x) / scale, y: (e.clientY - pan.y) / scale })
      },
      onLostPointerCapture() {
        setPan(undefined)
      },
    },
  }
}
