import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from 'react'

// Keep the panel in its dialog's focus scope, above scroll and container clipping.
export function usePopup(placement: 'start' | 'end' | 'left' = 'start', anchor?: RefObject<HTMLButtonElement | null>) {
  const id = useId()
  const buttonRef = useRef<HTMLButtonElement>(null)
  const trigger = anchor ?? buttonRef
  const panel = useRef<HTMLDivElement>(null)
  const [open, setOpen] = useState(false)

  useLayoutEffect(() => {
    if (!open) return
    const button = trigger.current!
    const popup = panel.current!
    popup.showPopover()
    const rect = button.getBoundingClientRect()
    const gap = 6
    const pad = 10
    const bottom = window.innerHeight - pad
    const below = bottom - rect.bottom - gap
    const above = rect.top - pad - gap
    if (placement === 'start') popup.style.minWidth = rect.width + 'px'
    const up = below < popup.offsetHeight && above > below
    if (placement !== 'left') popup.style.maxHeight = Math.min(352, up ? above : below) + 'px'
    const x =
      placement === 'left'
        ? rect.left - popup.offsetWidth - 12
        : placement === 'end'
          ? rect.right - popup.offsetWidth
          : rect.left
    popup.style.left = Math.max(pad, Math.min(x, window.innerWidth - popup.offsetWidth - pad)) + 'px'
    if (placement === 'left') popup.style.top = Math.max(pad, rect.bottom - popup.offsetHeight) + 'px'
    else if (up) popup.style.bottom = window.innerHeight - rect.top + gap + 'px'
    else popup.style.top = rect.bottom + gap + 'px'
    const focus =
      popup.querySelector<HTMLElement>('[aria-pressed="true"]') ??
      popup.querySelector<HTMLElement>('input, [role="listbox"], button:enabled')
    focus?.focus({ preventScroll: true })

    function outside(e: Event) {
      if (!popup.contains(e.target as Node) && !button.contains(e.target as Node)) setOpen(false)
    }
    function dismiss() {
      setOpen(false)
    }
    document.addEventListener('pointerdown', outside, true)
    document.addEventListener('focusin', outside)
    document.addEventListener('scroll', outside, true)
    window.addEventListener('resize', dismiss)
    return () => {
      document.removeEventListener('pointerdown', outside, true)
      document.removeEventListener('focusin', outside)
      document.removeEventListener('scroll', outside, true)
      window.removeEventListener('resize', dismiss)
    }
  }, [open, placement])

  function close() {
    setOpen(false)
    trigger.current?.focus({ preventScroll: true })
  }
  function keyDown(e: KeyboardEvent) {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'Escape' && open) {
      e.preventDefault()
      e.stopPropagation()
      close()
    } else if (e.key === 'Tab' && open) close()
    else if (!open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault()
      trigger.current?.click()
    }
  }
  return { id, trigger, panel, open, setOpen, close, keyDown }
}
