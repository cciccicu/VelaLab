'use strict'

// A deterministic illustration, not a recorded or live model exchange.
// Codex's console uses compact command, patch and MCP history cells. In that
// view an image block is represented as "Returned image" rather than a thumbnail.
// Reference: openai/codex @ cfbdbdcc, codex-rs/tui/src/{history_cell,exec_cell}.
// VelaLab @ edaae5e1: apps/cli/src/project.rs, apps/emulator-mcp/src/{packages,interaction}.rs.
const stages = [
  '读取 velalab-watchface 的开发说明和当前工程的 VWF 源码。',
  '修改时间绑定，分钟不足两位时在前面补零。',
  '通过命令行构建适用于小米手环 10 Pro 的 .face 文件。',
  '通过 MCP 安装表盘，检查设备回执，确认已切换。',
  '通过 MCP 获取屏幕截图，检查分钟是否显示为两位。'
]
const delays = [2250, 2600, 2200, 2400, 1900]
let stage = stages.length
let clock = null

function frame(index) {
  stage = index
  const selected = Math.min(stage, stages.length - 1)
  for (const item of all('[data-frame]')) {
    // Reserve the same number of rows through playback, even when the
    // terminal wraps on a small phone. Do not scroll the prompt out of view.
    item.classList.toggle('upcoming', Number(item.dataset.frame) > stage)
  }
  for (const btn of all('[data-step]')) {
    btn.setAttribute('aria-pressed', selected === Number(btn.dataset.step))
  }
  // Preserve the hardware image and use the same frame for the preview and its zoomed view.
  const image = stage < 3 ? 'p67-face.png' : 'flight-p67.png'
  $('#liveScreen').setAttribute('href', 'assets/' + image)
  $('#proStage').setAttribute('aria-label', stage < 3 ? '小米手环 10 Pro · 原厂表盘' : '小米手环 10 Pro · 安装后')
  put('#demoNote', stages[selected])
}

function stopReplay() {
  clearTimeout(clock)
  clock = null
  $('#playback').innerHTML = icon('play') + (stage < stages.length ? '继续播放' : '播放模拟会话')
}
function replay(next) {
  if (next >= stages.length) {
    frame(stages.length)
    stopReplay()
    return
  }
  $('#playback').innerHTML = icon('pause') + '暂停演示'
  clock = setTimeout(() => replay(next + 1), delays[next])
  frame(next)
}
$('#playback').onclick = () => {
  if (clock) stopReplay()
  else replay(stage >= stages.length ? 0 : stage)
}
for (const step of all('[data-step]')) step.onclick = () => {
  const index = Number(step.dataset.step)
  frame(index === stages.length - 1 ? stages.length : index)
  stopReplay()
}
switchPanel('data-view', 'data-viewpage', page => {
  stopReplay()
  $('#playback').hidden = page !== 'ai'
  $('#openExtension').hidden = page !== 'editor'
})
function showDisplay() {
  stopReplay()
  if (stage < 3) showPhoto('p67-face.png', '小米手环 10 Pro · 原厂表盘')
  else showPhoto('flight-p67.png', '小米手环 10 Pro · 安装后')
}
$('#watchBtn').onclick = $('#shotBtn').onclick = showDisplay
frame(stage)

// The extension tour uses actual regions of a single 3328 × 2220 screenshot.
// Controls belong to the website; no imitation VS Code chrome is added.
const crop = $('.tourCrop')
function showRegion(key) {
  crop.dataset.focus = key
  for (const item of all('[data-region]')) item.setAttribute('aria-pressed', item.dataset.region === key)
  for (const button of all('[data-area]')) button.hidden = key !== 'all'
  $('#vsRestore').hidden = key === 'all'
  put('#tourNote', key === 'all' ? '扩展实图 · 点选区域查看细节' : '扩展实图 · 点击图片还原完整窗口')
}
for (const button of all('[data-region], [data-area]')) button.onclick = () => {
  showRegion(button.dataset.region || button.dataset.area)
}
$('#vsRestore').onclick = () => showRegion('all')
showRegion('all')

// Pixel bounds in captures.js are inclusive and refer to the raw 432 × 514 frame.
const [nodeId, label, left, topY, right, bottomY] = captures.redmi.find(row => row[0] === 45)
const tapX = Math.floor((left + right) / 2)
const tapY = Math.floor((topY + bottomY) / 2)
const operations = [
  ['device_widget_tree', {instance:'watch', text:'记一笔'}, '找到控件 #' + nodeId + '「' + label + '」。'],
  ['device_interact', {instance:'watch', actions:[{type:'tap', x:tapX, y:tapY}]}, '点击控件中心 (' + tapX + ', ' + tapY + ')。'],
  ['device_screenshot', {instance:'watch'}, '返回的画面里已出现数字键盘。']
]
let operation = 0
let mcpClock
function inspectStep(index) {
  operation = index
  const [name, args, hint] = operations[index]
  const screen = index === 2 ? 'ledger-keypad-empty' : 'ledger-redmi'
  $('#mcpDevice').innerHTML = device('redmi', screen, hint)
  const glass = $('#mcpDevice .glass')
  if (index < 2) {
    const mark = document.createElement('button')
    mark.className = index ? 'hotspot tap' : 'hotspot'
    mark.setAttribute('aria-label', '点击记一笔')
    Object.assign(mark.style, {
      left: left / 432 * 100 + '%', top: topY / 514 * 100 + '%',
      width: (right - left + 1) / 432 * 100 + '%', height: (bottomY - topY + 1) / 514 * 100 + '%'
    })
    mark.onclick = () => {
      inspectStep(1)
      runOperations()
    }
    glass.append(mark)
  } else {
    glass.insertAdjacentHTML('beforeend', '<button class="frameZoom" aria-label="查看键盘截图"></button>')
    glass.lastChild.onclick = () => showPhoto(screen + '.png', 'REDMI Watch 5 eSIM · 点击后')
  }
  for (const button of all('[data-shot]')) button.setAttribute('aria-pressed', Number(button.dataset.shot) === index)
  put('#mcpOp', JSON.stringify({name, arguments:args}))
  put('#mcpHint', hint)
}
function stopOperations() {
  clearTimeout(mcpClock)
  mcpClock = null
  $('#mcpPlay').innerHTML = icon('play') + (operation === 2 ? '重播' : '播放')
}
function runOperations() {
  stopOperations()
  if (operation === 2) inspectStep(0)
  $('#mcpPlay').innerHTML = icon('pause') + '暂停'
  mcpClock = setTimeout(() => {
    inspectStep(operation + 1)
    if (operation < 2) runOperations()
    else stopOperations()
  }, operation === 0 ? 1700 : 950)
}
for (const button of all('[data-shot]')) button.onclick = () => {
  inspectStep(Number(button.dataset.shot))
  stopOperations()
}
$('#mcpPlay').onclick = () => mcpClock ? stopOperations() : runOperations()
inspectStep(0)
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) return
  stopReplay()
  stopOperations()
})
