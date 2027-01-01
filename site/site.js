const $ = selector => document.querySelector(selector)
const all = selector => document.querySelectorAll(selector)
const reduced = matchMedia('(prefers-reduced-motion: reduce)')
const story = $('.story')
const stage = $('.stage')
const device = $('.device')
const scene = $('.scene')
const steps = all('[data-step]')
const tap = $('.tap-mark')
const models = {
  redmi: 'REDMI Watch 5', band10: '小米手环 10',
  band: '小米手环 9', pro: '小米手环 10 Pro', s5: '小米 Watch S5 46mm'
}
let details, images, display

function preview(index) {
  display = index
  const selected = images[index]
  const model = selected.dataset.preview
  const preset = deviceCatalog.find(item => item.name === models[model])
  const sameDevice = device.dataset.model === model
  const name = model === 'redmi' ? preset.name + ' eSIM' : preset.name
  const caption = model === 'redmi' ? selected.ariaLabel + ' · ' : ''
  const screen = $('#screen')
  for (const item of images) {
    if (images.length > 1) item.ariaPressed = String(item === selected)
  }
  $('#model-name').textContent = name
  $('#resolution').textContent = caption + preset.screen
  screen.src = selected.querySelector('img').src
  screen.alt = name + ' · ' + (model === 'redmi' ? selected.ariaLabel : model === 'band10' ? '喝水记录' : '夜航表盘')
  device.dataset.model = model
  if (reduced.matches) return
  if (sameDevice) screen.animate([{ opacity: .45 }, { opacity: 1 }], { duration: 180 })
  else device.animate(
    [{ transform: 'scale(.94)', opacity: .45 }, { transform: 'scale(1)', opacity: 1 }],
    { duration: 330, easing: 'ease-out' }
  )
}
function chooseImage(index) {
  if (frame) pause()
  preview(index)
}
for (const button of all('[data-direction]')) button.onclick = () => {
  chooseImage((display + Number(button.dataset.direction) + images.length) % images.length)
}
$('.zoom').onclick = () => {
  if (frame) pause()
  $('#original img').src = $('#screen').src
  $('#original img').alt = $('#screen').alt
  $('#original p').textContent = $('#model-name').textContent + ' · ' + $('#resolution').textContent
  $('#original').showModal()
}

// Keep the example local. The timeline shows the work a connected assistant can do.
const stepDuration = 3400
const resultTime = (steps.length - 1) * stepDuration
let duration, position
let started
let frame
let activeStep

function seek(ms) {
  position = Math.max(0, Math.min(ms, duration))
  $('.progress').style.setProperty('--played', position / duration)
  const selected = Math.min(steps.length - 1, Math.floor(position / stepDuration))
  if (selected === activeStep) return
  activeStep = selected
  steps.forEach((button, index) => {
    button.ariaPressed = String(index === selected)
    button.classList.toggle('pending', index > selected)
  })
  details.forEach((pane, index) => { pane.hidden = index !== selected })
  $('#counter').textContent = '0' + (selected + 1) + ' / 0' + steps.length
}

function playbackButtons(running, finished = false) {
  tap.style.opacity = 0
  scene.classList.toggle('playing', running)
  const label = running ? '暂停' : finished ? '重播' : '播放'
  const icon = running ? '#pause' : finished ? '#undo' : '#play'
  for (const button of all('#toggle, #playback')) {
    button.querySelector('use').setAttribute('href', icon)
    button.ariaLabel = button.title = label + '演示'
  }
  for (const text of all('#toggle span, #playback span')) text.textContent = label
}

function pause() {
  cancelAnimationFrame(frame)
  frame = null
  playbackButtons(false, position === duration)
}

function advance(now) {
  seek(now - started)
  if (!reduced.matches && activeStep === steps.length - 1) {
    const progress = (position - resultTime) / (duration - resultTime)
    const model = Math.min(images.length - 1, Math.floor(progress * images.length))
    if (model !== display) preview(model)
    const point = images[model].dataset.tap
    if (point) {
      const [x, y] = point.split(' ')
      const phase = Math.max(0, progress * images.length - model - .58) / .42
      tap.style.left = x
      tap.style.top = y
      tap.style.opacity = Math.sin(phase * Math.PI)
      tap.style.scale = .55 + phase
    } else tap.style.opacity = 0
  }
  if (position === duration) pause()
  else frame = requestAnimationFrame(advance)
}

function play() {
  if (frame) return
  if (position === duration) {
    seek(0)
    if (display !== 0 && images[0].dataset.preview === 'redmi') preview(0)
  }
  started = performance.now() - position
  playbackButtons(true)
  frame = requestAnimationFrame(advance)
}

function expand() {
  if (scene.classList.contains('compact')) $('#ai').scrollIntoView()
}

$('#play-story').onclick = () => { seek(duration); play() }
$('#toggle').onclick = $('#playback').onclick = () => {
  expand()
  if (frame) pause()
  else play()
}
steps.forEach((button, index) => button.onclick = () => {
  expand()
  seek(index * stepDuration)
  pause()
})
function selectProject(key) {
  const playing = Boolean(frame)
  cancelAnimationFrame(frame)
  frame = null
  for (const button of all('[data-project]')) button.ariaPressed = String(button.dataset.project === key)
  for (const panel of all('[data-source]')) panel.hidden = panel.dataset.source !== key

  const demo = $('.activity [data-source]:not([hidden])')
  $('.assistant .prompt').textContent = demo.dataset.prompt
  details = demo.querySelectorAll('[data-detail]')
  steps.forEach((button, i) => {
    button.querySelector('b').textContent = details[i].dataset.title
    button.querySelector('small').textContent = details[i].dataset.hint
  })
  images = demo.querySelectorAll('[data-preview]')
  images.forEach((item, i) => item.onclick = () => {
    if (images.length === 1) $('.zoom').click()
    else chooseImage(i)
  })
  for (const arrow of all('[data-direction]')) arrow.hidden = images.length === 1
  preview(key === 'vwf' ? 2 : 0)
  duration = resultTime + Math.max(stepDuration, images.length * 1250)
  activeStep = null
  seek(duration)
  playbackButtons(false)
  if (playing) play()

  const [source, output] = {ux:['index.ux','.rpk'], vwf:['Flight.vwf','.face'], native:['page.c','.canopus']}[key]
  $('#file-name').textContent = source
  $('#file-type').textContent = output
  $('.editor').dataset.active = key
}
for (const button of all('[data-project]')) button.onclick = () => {
  if (button.ariaPressed !== 'true') selectProject(button.dataset.project)
}
selectProject('ux')

function ease(ratio) {
  const x = Math.max(0, Math.min(1, ratio))
  return x * x * (3 - 2 * x)
}
const header = $('header')
const navLinks = Array.from(all('#nav a'), link => [link, $(link.hash)])
const intro = all('.intro, .scroll-cue')
const extra = all('.activity, .expanded-title, .player')
let lastMove
let activeLink
function arrange() {
  const offset = header.offsetHeight
  const progress = (offset - story.getBoundingClientRect().top) / (story.offsetHeight - stage.offsetHeight)
  const move = reduced.matches ? Number(progress >= .5) : ease(progress / .8)
  if (lastMove !== move) {
    lastMove = move
    scene.style.setProperty('--move', move)
    scene.style.setProperty('--intro', 1 - ease(move / .34))
    scene.style.setProperty('--reveal', ease((move - .24) / .44))
    scene.classList.toggle('compact', move < .92)
    for (const node of intro) node.inert = move > .35
    for (const node of extra) node.inert = move < .9
    if (move === 0 && frame) pause()
  }
  const section = navLinks.findLast(([, target]) => target.getBoundingClientRect().top <= offset + innerHeight * .3)
  if (section?.[0] !== activeLink) {
    activeLink?.removeAttribute('aria-current')
    activeLink = section?.[0]
    activeLink?.setAttribute('aria-current', 'location')
  }
}
window.addEventListener('scroll', arrange, { passive: true })
window.addEventListener('resize', arrange)
reduced.addEventListener('change', arrange)
arrange()

if (!reduced.matches) {
  const rise = (el, delay) => el.animate(
    [{ opacity: 0, transform: 'translateY(18px)' }, { opacity: 1, transform: 'none' }],
    { duration: 600, delay, easing: 'cubic-bezier(.2,.65,.28,1)', fill: 'backwards' }
  )
  all('.intro > *').forEach((el, i) => rise(el, 45 + i * 60))
  const observer = new IntersectionObserver(entries => {
    for (const entry of entries) if (entry.isIntersecting) {
      rise(entry.target, entry.target.classList.contains('pane') ? 90 : 0)
      observer.unobserve(entry.target)
    }
  }, { threshold: .08 })
  for (const el of all('.features article, .description, .center, .pane, .end')) observer.observe(el)
}

// Each selection determines the next list and the exact firmware used by the command.
function options(container, items, current, label, choose) {
  const buttons = items.map(item => {
    const button = document.createElement('button')
    button.textContent = label(item)
    button.ariaPressed = String(item === current)
    button.onclick = () => {
      for (const sibling of container.children) sibling.ariaPressed = String(sibling === button)
      choose(item)
    }
    return button
  })
  container.replaceChildren(...buttons)
  choose(current)
}

function selectModel(model) {
  $('#product').textContent = model.name
  $('#dimensions').textContent = model.screen + ' 像素'
  options($('#variants'), model.boards, model.boards[0], board => board.label, board => {
    $('#limitation').hidden = !board.note
    $('#limitation').textContent = board.note || ''
    options($('#releases'), board.versions, board.versions[0], version => version, version => {
      $('#creation-title').textContent = model.name + ' · ' + board.label
      $('#chosen').textContent = '原厂固件 ' + version + '，启用调试工具和中文初始化。'
      $('#creation code').textContent = 'velalab emulator create ' + board.id + '@' + version +
        ' lab --debug-service enabled --setup zh_CN\nvelalab device lab start'
    })
  })
}

function selectFamily(selected, name) {
  for (const family of all('[data-family]')) family.ariaPressed = String(family === selected)
  const models = deviceCatalog.filter(model => model.name.startsWith(selected.dataset.family))
  const list = $('#model-list')
  const initial = name ? models.find(model => model.name === name) : models[0]
  options(list, models, initial, model => model.name.replace('小米 Watch ', 'Watch '), selectModel)
  models.forEach((model, i) => {
    const icon = $('.studio-title .icon').cloneNode(true)
    icon.querySelector('use').setAttribute('href', '#' + model.shape)
    list.children[i].prepend(icon)
  })
}
for (const family of all('[data-family]')) family.onclick = () => selectFamily(family)
selectFamily($('[data-family]'), '小米手环 10')
$('#create').onclick = () => $('#creation').showModal()

// Match the text in the screen capture with its original pixel coordinates.
const list = $('.nodes')
function inspect(index) {
  const [, , x, y, right, bottom] = captures.redmi[index]
  $('#node-position').textContent = x + ', ' + y
  $('#node-size').textContent = (right - x + 1) + ' × ' + (bottom - y + 1)
  for (const node of all('[data-node]')) node.ariaPressed = String(Number(node.dataset.node) === index)
  const row = list.children[index]
  if (row.offsetTop < list.scrollTop || row.offsetTop + row.offsetHeight > list.scrollTop + list.clientHeight) {
    list.scrollTop = row.offsetTop - 2 * row.offsetHeight
  }
}
captures.redmi.forEach(([id, label, x, y, right, bottom], index) => {
  const node = document.createElement('button')
  const number = document.createElement('span')
  number.textContent = '#' + id
  node.append(number, label)
  node.dataset.node = index
  const area = document.createElement('button')
  area.dataset.node = index
  area.ariaLabel = '查看控件 ' + label
  area.tabIndex = -1
  Object.assign(area.style, {
    left: x / 432 * 100 + '%', top: y / 514 * 100 + '%',
    width: (right - x + 1) / 432 * 100 + '%', height: (bottom - y + 1) / 514 * 100 + '%'
  })
  area.onclick = node.onclick = () => inspect(index)
  list.append(node)
  $('.hotspots').append(area)
})
inspect(1)

function switchPanel(controls, panels, onSelect) {
  const buttons = all('[' + controls + ']')
  for (const button of buttons) button.onclick = () => {
    const key = button.getAttribute(controls)
    for (const item of buttons) item.ariaPressed = String(item === button)
    for (const panel of all('[' + panels + ']')) panel.hidden = panel.getAttribute(panels) !== key
    onSelect?.(key)
  }
}
switchPanel('data-mode', 'data-example')
function describeTool(key) {
  $('#tool-title').textContent = { phone:'手机伴侣', hardware:'传感器', app:'应用与资源', system:'终端' }[key]
  $('.tool-description').textContent = $('[data-tool="' + key + '"] small').textContent
}
switchPanel('data-tool', 'data-panel', describeTool)
describeTool('phone')
$('.phone-link').onclick = () => $('[data-tool="phone"]').click()

for (const block of all('.copyable')) {
  const button = $('#copy-template').content.firstElementChild.cloneNode(true)
  block.append(button)
  const icon = button.querySelector('use')
  button.onclick = async () => {
    try {
      await navigator.clipboard.writeText(block.querySelector('code').textContent)
      icon.setAttribute('href','#check')
      button.ariaLabel = '已复制'
      setTimeout(() => {
        icon.setAttribute('href','#copy')
        button.ariaLabel = '复制代码'
      }, 1600)
    } catch {
      getSelection().selectAllChildren(block.querySelector('code'))
      button.title = '请手动复制所选代码'
      button.ariaLabel = button.title
    }
  }
}
for (const button of all('[data-guide]')) button.onclick = () => {
  if (frame) pause()
  $('#' + button.dataset.guide).showModal()
}
$('#credits').onclick = () => $('#about').showModal()
$('#about .logo').onclick = () => $('#about').close()
for (const panel of all('dialog')) panel.addEventListener('click', event => {
  if (event.target !== panel) return
  const box = panel.getBoundingClientRect()
  if (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom) panel.close()
})

const menu = $('.menu')
function setMenu(open) {
  menu.ariaExpanded = String(open)
  $('#nav').classList.toggle('open', open)
  menu.querySelector('use').setAttribute('href', open ? '#close' : '#menu')
}
menu.onclick = () => setMenu(menu.ariaExpanded !== 'true')
document.addEventListener('click', event => {
  if (!menu.contains(event.target)) setMenu(false)
})
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && menu.ariaExpanded === 'true') {
    setMenu(false)
    menu.focus()
  }
})
