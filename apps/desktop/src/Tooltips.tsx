import { useEffect, useRef } from 'react'

// Icon buttons use their accessible name as the visible hint.
export function Tooltips() {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const tip = ref.current!
    let timer: number
    function hide() {
      clearTimeout(timer)
      if (tip.matches(':popover-open')) tip.hidePopover()
    }
    function show(e: Event) {
      const button = (e.target as Element).closest<HTMLButtonElement>(
        'button.icon[aria-label], button[data-hint]',
      )
      if (!button || (e.type === 'focusin' && !button.matches(':focus-visible'))) return
      hide()
      timer = window.setTimeout(() => {
        if (!button.offsetWidth || button.getAttribute('aria-expanded') === 'true') return
        const rect = button.getBoundingClientRect()
        tip.textContent = button.dataset.hint ?? button.getAttribute('aria-label')
        tip.showPopover()
        const x = rect.left + (rect.width - tip.offsetWidth) / 2
        tip.style.left = Math.max(6, Math.min(x, window.innerWidth - tip.offsetWidth - 6)) + 'px'
        tip.style.top =
          (rect.bottom + tip.offsetHeight + 12 <= window.innerHeight
            ? rect.bottom + 6
            : rect.top - tip.offsetHeight - 6) + 'px'
      }, 420)
    }
    const dismiss = ['pointerout', 'pointerdown', 'focusout', 'keydown', 'scroll']
    document.addEventListener('pointerover', show)
    document.addEventListener('focusin', show)
    for (const event of dismiss) document.addEventListener(event, hide, true)
    return () => {
      hide()
      document.removeEventListener('pointerover', show)
      document.removeEventListener('focusin', show)
      for (const event of dismiss) document.removeEventListener(event, hide, true)
    }
  }, [])
  return <div ref={ref} className="tooltip" popover="manual" aria-hidden />
}
