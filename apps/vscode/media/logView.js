import {
  mount,
  context,
  call,
  copy,
  tools,
  main,
  el,
  input,
  select,
  button,
  note,
  poll,
  small,
} from './panel.js'

const sources = {
  quickapp: '快应用',
  navigation: '页面导航',
  system: '系统',
  qemu: '模拟器',
  companion: '蓝牙伴侣',
  uart: '串口记录',
}
const guest = (id) => ['quickapp', 'navigation', 'system'].includes(id)
const record = (e) => ({ ...e, meta: [e.time, e.task, e.level, e.tag].filter((v) => v != null).join(' · ') })
const line = (r) => (r.meta ? r.meta + '  ' : '') + r.message
mount(
  () => {
    main.className = 'log-list'
    main.tabIndex = 0
    const cache = new Map()
    let active,
      visible = [],
      anchor
    const source = select(context.official ? { system: '官方模拟器' } : sources, '日志来源', change)
    const level = select(
      { '': '全部级别', error: '仅错误', warn: '警告', INFO: '信息', DEBUG: '调试', LOG: '日志' },
      '日志级别',
      filter,
    )
    const query = input('搜索日志', '', 'search')
    query.className = 'grow'
    const task = input('任务 ID', '', 'search')
    task.size = 8
    const tag = input('标签', '', 'search')
    tag.size = 10
    const pause = button('暂停', () => {
      active.paused = !active.paused
      play()
    })
    const end = button('到底部', () => {
      active.bottom = true
      main.scrollTop = main.scrollHeight
      summary()
    })
    const refresh = button('刷新', () => {
      active.loaded = false
      active.cursor = undefined
      active.bottom = true
      play(true)
    })
    const clear = button('清屏', () => {
      active.rows = []
      active.selected.clear()
      render()
    })
    const reset = button('重置筛选', () => {
      task.value = tag.value = level.value = query.value = ''
      filter()
    })
    const selectedText = () =>
      visible
        .filter((r) => active.selected.has(r))
        .map(line)
        .join('\n')
    const selection = button('复制', () =>
      copy(active.selected.size ? selectedText() : visible.map(line).join('\n')),
    )
    const save = button(
      '导出',
      async () => {
        const file = await call('save', { text: visible.map(line).join('\n') })
        if (file) note('已导出 · ' + file)
      },
      '导出筛选结果',
    )
    tools.append(source, level, query, task, tag, reset, pause, refresh, clear, end, selection, save)
    function summary() {
      const n = active.selected.size
      const live = guest(active.id) && context.running
      pause.hidden = !live
      pause.textContent = active.paused ? '继续' : '暂停'
      end.hidden = active.bottom
      selection.textContent = n ? '复制 ' + n + ' 条' : '复制全部'
      selection.disabled = save.disabled = !visible.length
      reset.hidden = !(task.value || tag.value || level.value || query.value)
      note(
        [
          context.name,
          active.origin,
          live && (active.paused ? '已暂停' : '实时跟随'),
          visible.length + ' 条',
          active.warning,
        ]
          .filter(Boolean)
          .join(' · '),
      )
    }
    function paintSelection() {
      for (const node of main.querySelectorAll('[data-index]'))
        node.classList.toggle('selected', active.selected.has(visible[node.dataset.index]))
      summary()
    }
    function render() {
      const s = active
      const keyword = s.query.toLowerCase()
      visible = s.rows.filter(
        (r) =>
          (!keyword || line(r).toLowerCase().includes(keyword)) &&
          (!s.task || String(r.task) === s.task) &&
          (!s.tag || r.tag?.toLowerCase().includes(s.tag.toLowerCase())) &&
          (!s.level ||
            (s.level === 'error'
              ? r.error || r.level?.startsWith('ERROR')
              : s.level === 'warn'
                ? r.level?.startsWith('WARN')
                : s.level === r.level)),
      )
      s.selected = new Set(visible.filter((r) => s.selected.has(r)))
      const top = main.scrollTop
      main.replaceChildren(
        ...visible.map((r, i) => {
          const node = el('div', { className: r.error ? 'error' : r.level?.startsWith('WARN') ? 'warn' : '' })
          node.dataset.index = i
          if (r.meta) node.append(small(r.meta))
          node.append(el('span', {}, r.message))
          return node
        }),
      )
      if (!visible.length)
        main.append(el('div', { className: 'empty' }, s.loaded ? '没有匹配的记录' : '等待读取…'))
      main.scrollTop = s.bottom ? main.scrollHeight : top
      paintSelection()
    }
    function filter() {
      Object.assign(active, {
        query: query.value.trim(),
        tag: tag.value.trim(),
        task: task.value.trim(),
        level: level.value,
      })
      active.selected.clear()
      anchor = undefined
      render()
    }
    for (const field of [query, tag, task]) field.oninput = filter

    const reader = poll(async (valid) => {
      const s = active
      const live = guest(s.id) && context.running
      if (s.loaded && (!live || s.paused)) return false
      if (live && !context.official && (!context.ready || !context.tools)) {
        note(!context.tools ? '固件日志需要设备调试工具，可选择宿主机日志' : '等待设备启动…')
        return false
      }
      if (!context.hasLogs && !context.running) {
        note('该设备尚未运行过')
        return false
      }
      let hadNew = false
      if (!guest(s.id)) {
        const data = await call('host')
        if (!valid()) return false
        s.rows = data[s.id]
          .split(/\r?\n/)
          .filter(Boolean)
          .map((message) => ({ message }))
        s.origin = (data.running ? '本次运行' : '上次运行') + ' · ' + data.path
      } else {
        const batch = await call('read', { source: s.id, cursor: s.cursor })
        if (!valid()) return false
        const append = s.cursor != null
        s.cursor = batch.cursor
        hadNew = batch.entries.length > 0
        if (s.loaded && !hadNew && !batch.gap && !batch.truncated)
          return live && !s.paused && s.cursor != null ? 2000 : false
        if (!append) s.rows = []
        if (batch.gap) s.warning = '续读位置已变化，部分记录可能缺失或重复'
        else if (batch.truncated) s.warning = '已截断较早记录'
        s.origin = live ? '' : '固件存档'
        s.rows = s.rows.concat(batch.entries.map(record)).slice(-1500)
      }
      s.loaded = true
      render()
      if (!live || s.paused || s.cursor == null) return false
      // Back off guest log polling to match Desktop UI and avoid MCP lock contention.
      return hadNew ? 1000 : 2000
    }, 1000)
    function play(reload = false) {
      reader.stop()
      if (reload) active.warning = ''
      summary()
      reader.start()
    }
    function change(id, intent) {
      if (active) active.scroll = main.scrollTop
      anchor = undefined
      source.value = id
      if (!cache.has(id))
        cache.set(id, {
          id,
          rows: [],
          selected: new Set(),
          level: '',
          query: '',
          tag: '',
          task: '',
          bottom: true,
          scroll: 0,
        })
      active = cache.get(id)
      if (intent) {
        Object.assign(active, {
          level: '',
          query: '',
          tag: '',
          task: String(intent.task ?? ''),
          bottom: true,
          paused: false,
        })
        active.selected.clear()
      }
      query.value = active.query
      task.value = active.task
      tag.value = active.tag
      level.value = active.level
      task.hidden = level.hidden = context.official || !guest(id)
      tag.hidden = !guest(id)
      render()
      if (!active.bottom) main.scrollTop = active.scroll
      play()
      if (intent?.app && !intent.task) note(intent.app + ' 暂无任务 ID，显示全部快应用日志')
    }
    main.onscroll = () => {
      if (!active || document.hidden) return
      active.bottom = main.scrollHeight - main.clientHeight - main.scrollTop < 6
      end.hidden = active.bottom
    }
    main.onmousedown = (e) => {
      if (e.ctrlKey || e.shiftKey) {
        e.preventDefault()
        getSelection().removeAllRanges()
        main.focus()
      }
    }
    main.onclick = (e) => {
      if (!getSelection().isCollapsed) return
      const node = e.target.closest('[data-index]')
      if (!node) return
      const index = Number(node.dataset.index)
      if (!e.ctrlKey && !e.metaKey) active.selected.clear()
      const last = visible.indexOf(anchor)
      if (e.shiftKey && last >= 0) {
        for (const r of visible.slice(Math.min(index, last), Math.max(index, last) + 1))
          active.selected.add(r)
      } else {
        anchor = visible[index]
        if (active.selected.has(anchor)) active.selected.delete(anchor)
        else active.selected.add(anchor)
      }
      if (active.selected.size) active.bottom = false
      paintSelection()
    }
    main.oncopy = (e) => {
      if (active.selected.size && getSelection().isCollapsed) {
        e.preventDefault()
        e.clipboardData.setData('text/plain', selectedText())
      }
    }
    main.onkeydown = (e) => {
      if (e.ctrlKey && e.code === 'KeyA') {
        e.preventDefault()
        getSelection().removeAllRanges()
        active.selected = new Set(visible)
        paintSelection()
      }
      if (e.key === 'Escape') {
        active.selected.clear()
        paintSelection()
      }
    }
    document.onkeydown = (e) => {
      if (e.ctrlKey && e.code === 'KeyF') {
        e.preventDefault()
        query.focus()
        query.select()
      }
    }
    return {
      update(s, first) {
        if (s.official && first) change('system')
        else if (!s.official && s.intent && !(s.intent.automatic && active && (active.paused || active.id !== 'quickapp')))
          change(s.intent.source, s.intent)
        else if (first) change(s.running && !s.tools ? 'qemu' : 'quickapp')
        else play()
      },
      visible(show) {
        if (show) play()
        else reader.stop()
      },
      dispose() {
        reader.stop()
        document.onkeydown =
          main.onclick =
          main.oncopy =
          main.onkeydown =
          main.onscroll =
          main.onmousedown =
            null
      },
    }
  },
  () => '',
)
