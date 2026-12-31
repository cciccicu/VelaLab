import type { ReactNode, RefObject } from 'react'
import { ChevronDown } from 'lucide-react'
import { usePopup } from './usePopup'

export function ActionMenu({
  title,
  icon,
  label,
  disabled,
  placement,
  anchor,
  children,
}: {
  title: string
  icon?: ReactNode
  label?: string
  disabled?: boolean
  placement?: 'end' | 'left'
  anchor?: RefObject<HTMLButtonElement | null>
  children: ReactNode
}) {
  const popup = usePopup(placement ?? 'end', anchor)
  return (
    <div className="action-menu" onKeyDown={popup.keyDown}>
      <button
        type="button"
        ref={popup.trigger}
        className={label ? 'menu-trigger' : 'icon'}
        disabled={disabled}
        data-hint={label && label !== title ? title : undefined}
        aria-label={label ?? title}
        aria-controls={popup.open ? popup.id : undefined}
        aria-expanded={popup.open}
        onClick={() => popup.setOpen(!popup.open)}
      >
        {icon}
        {label && (
          <>
            {label}
            <ChevronDown />
          </>
        )}
      </button>
      {popup.open && (
        <div
          id={popup.id}
          ref={popup.panel}
          popover="manual"
          className="popup menu-list"
          onKeyDown={(e) => {
            if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return
            e.preventDefault()
            const items = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('button:enabled'))
            const index = items.indexOf(document.activeElement as HTMLButtonElement)
            const step = e.key === 'ArrowDown' ? 1 : -1
            const next =
              e.key === 'Home'
                ? 0
                : e.key === 'End'
                  ? items.length - 1
                  : (index + step + items.length) % items.length
            items[next]?.focus()
          }}
          onClick={(e) => {
            if ((e.target as Element).closest('button')) popup.close()
          }}
        >
          {children}
        </div>
      )}
    </div>
  )
}
