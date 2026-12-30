import { Fragment, useLayoutEffect, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Check, ChevronDown, Search } from 'lucide-react'
import { usePopup } from './usePopup'

type Option<T> = {
  value: T
  label: string
  icon?: ReactNode
  detail?: string
  group?: string
  disabled?: boolean
}

type Props<T extends string> = {
  label: string
  value: T | undefined
  options: Option<T>[]
  onChange: (value: T) => void
  search?: string
  disabled?: boolean
  className?: string
}

export function Picker<T extends string>({
  label,
  value,
  options,
  onChange,
  search,
  disabled,
  className,
}: Props<T>) {
  const popup = usePopup()
  const [query, setQuery] = useState('')
  const [highlight, setHighlight] = useState<T>()
  const selected = options.find((item) => item.value === value)
  const matches = options.filter((item) => item.label.toLowerCase().includes(query.trim().toLowerCase()))
  const enabled = matches.filter((item) => !item.disabled)
  const current = Math.max(
    0,
    enabled.findIndex((item) => item.value === highlight),
  )
  const focused = enabled[current]
  const activeId = focused && popup.id + '-' + matches.indexOf(focused)

  function choose(item: Option<T>) {
    popup.close()
    if (item.value !== value) onChange(item.value)
  }

  useLayoutEffect(() => {
    if (popup.open && activeId) document.getElementById(activeId)?.scrollIntoView({ block: 'nearest' })
  }, [popup.open, activeId, query])

  function keyboard(e: KeyboardEvent) {
    popup.keyDown(e)
    if (!popup.open || e.nativeEvent.isComposing) return
    const last = enabled.length - 1
    let index = current
    switch (e.key) {
      case 'ArrowDown':
        index = current === last ? 0 : current + 1
        break
      case 'ArrowUp':
        index = current === 0 ? last : current - 1
        break
      case 'Home':
        index = 0
        break
      case 'End':
        index = last
        break
      case ' ':
        if (search) return
      // A focused listbox also accepts Space.
      case 'Enter':
        e.preventDefault()
        if (focused) choose(focused)
        return
      default:
        return
    }
    e.preventDefault()
    setHighlight(enabled[index]?.value)
  }

  return (
    <div className={'picker ' + (className ?? '')} onKeyDown={keyboard}>
      <button
        ref={popup.trigger}
        type="button"
        className="picker-button"
        aria-label={label + (selected ? '，' + selected.label : '')}
        aria-haspopup="listbox"
        aria-expanded={popup.open}
        aria-controls={popup.open ? popup.id : undefined}
        disabled={disabled}
        onClick={() => {
          setHighlight(value)
          setQuery('')
          popup.setOpen(!popup.open)
        }}
      >
        {selected?.icon}
        <span>{selected?.label ?? label}</span>
        <ChevronDown className="picker-arrow" />
      </button>
      {popup.open && (
        <div ref={popup.panel} popover="manual" className="popup picker-popup">
          {search && (
            <div className="picker-search">
              <Search size={15} />
              <input
                role="combobox"
                aria-label={search}
                aria-expanded="true"
                aria-controls={popup.id}
                aria-activedescendant={activeId}
                autoComplete="off"
                placeholder={search}
                value={query}
                onChange={(e) => {
                  setHighlight(undefined)
                  setQuery(e.target.value)
                }}
              />
            </div>
          )}
          <div
            role="listbox"
            id={popup.id}
            aria-label={label}
            tabIndex={search ? undefined : -1}
            aria-activedescendant={search ? undefined : activeId}
            onMouseDown={(e) => e.preventDefault()}
          >
            {matches.map((item, i) => (
              <Fragment key={item.value}>
                {item.group && matches[i - 1]?.group !== item.group && (
                  <div className="picker-group">{item.group}</div>
                )}
                <div
                  role="option"
                  id={popup.id + '-' + i}
                  aria-selected={item === selected}
                  aria-disabled={item.disabled}
                  data-focused={item === focused}
                  onPointerMove={() => {
                    if (!item.disabled) setHighlight(item.value)
                  }}
                  onClick={() => {
                    if (!item.disabled) choose(item)
                  }}
                >
                  {item.icon}
                  <span>{item.label}</span>
                  {item.detail && <small>{item.detail}</small>}
                  {item === selected ? <Check className="picker-check" /> : <i />}
                </div>
              </Fragment>
            ))}
            {!matches.length && <div className="picker-empty">没有匹配的选项</div>}
          </div>
        </div>
      )}
    </div>
  )
}
