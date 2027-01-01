'use strict';
const $ = selector => document.querySelector(selector)
const all = selector => document.querySelectorAll(selector)
const $$ = selector => Array.from(all(selector));
const repo="https://github.com/cciccicu/VelaLab", doc=p=>repo+'/blob/main/'+p;
const icons={
plus:'<path d="M12 4v16M4 12h16"/>',
minus:'<path d="M4 12h16"/>',
maximize:'<rect x="5" y="5" width="14" height="14" rx="1"/>',
vela:'<path stroke="none" fill="currentColor" d="M1 4h5.4L13 17.2 11.1 21h-1.6zM9.7 4H23l-8.2 16.4-2.1-4.3L17 7.7h-5.45z"/>',
vs:'<path stroke="none" fill="currentColor" d="m17.5 1 5 2.35v17.3l-5 2.35L6.6 14.7l-4 3.1L.5 16.65 5 12 .5 7.35 2.6 6.2l4 3.1z"/><path d="M17.2 6.8v10.4L10.3 12Z" stroke="none" fill="#fff"/>',
github:'<path fill="currentColor" stroke="none" d="M12 1a11.25 11.25 0 0 0-3.56 21.92c.56.11.77-.24.77-.54v-2.1c-3.14.68-3.8-1.33-3.8-1.33-.5-1.3-1.25-1.65-1.25-1.65-1.02-.7.08-.69.08-.69 1.13.08 1.73 1.17 1.73 1.17 1 1.71 2.64 1.22 3.28.93.1-.73.39-1.22.71-1.5-2.5-.28-5.13-1.25-5.13-5.56 0-1.23.44-2.24 1.16-3.02-.11-.28-.5-1.42.11-2.98 0 0 .95-.3 3.1 1.15a10.75 10.75 0 0 1 5.63 0c2.15-1.45 3.1-1.15 3.1-1.15.61 1.56.22 2.7.11 2.98.73.78 1.16 1.79 1.16 3.02 0 4.32-2.64 5.27-5.15 5.55.41.35.77 1.04.77 2.1v3.08c0 .3.21.65.78.54A11.25 11.25 0 0 0 12 1Z"/>',
dial:'<rect x="5" y="5" width="14" height="14" rx="5"/><path d="m8.2 5 1-3h5.6l1 3M8 19l1 3h6l1-3M12 8v4l2 1"/>',
chip:'<rect x="5" y="5" width="14" height="14" rx="2.5"/><path d="M9 2v3m6-3v3m-6 14v3m6-3v3M2 9h3m14 0h3M2 15h3m14 0h3M9 9h6v6H9z"/>',
grid:'<rect x="3" y="3" width="7" height="7" rx="1.6"/><rect x="14" y="3" width="7" height="7" rx="1.6"/><rect x="3" y="14" width="7" height="7" rx="1.6"/><rect x="14" y="14" width="7" height="7" rx="1.6"/>',
spark:'<path d="M10 3q.75 9 9 10-8.25 1-9 9-1-8-8-9 7-1 8-10Z" fill="currentColor" stroke-width="1.2"/><path d="M18.5 2v6m-3-3h6"/>',
plug:'<path d="m13 7 4-4m0 8 4-4m-11-2 9 9M11 6l-4 4a5 5 0 0 0 7 7l4-4M7 17l-5 5"/>',
win:'<path fill="currentColor" stroke="none" d="M2 2h9v9H2zm11 0h9v9h-9zM2 13h9v9H2zm11 0h9v9h-9z"/>',
apple:'<path fill="currentColor" stroke="none" d="M17.5 1c.1 2.5-1.8 5.1-4.8 5.1C12.5 3.4 15 1.1 17.5 1Zm3.4 7.5c-4 2.4-3.4 7.5.7 9.1-1.7 3.4-3.4 5.6-5.3 5.2-2.1-.6-3.4-1.7-6.8-.2-3.1 1.4-7.4-6.2-6.7-11.2.6-4.4 4.2-6.1 7.9-4.8 3.5 1.5 5.8-3.2 10.2 1.9Z"/>',
book:'<path d="M12 6q-4-3-10-1v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14"/>',
box:'<path d="m12 2 9 5v10l-9 5-9-5V7l9-5ZM3 7l9 5 9-5m-9 5v10M7 5l9 5"/>',
files:'<path d="M8 17H3V2h11l3 3"/><path d="M8 7h9l4 4v11H8zM16 7v5h5"/>',
branch:'<circle cx="6" cy="5" r="3"/><circle cx="6" cy="19" r="3"/><circle cx="18" cy="5" r="3"/><path d="M6 8v8m12-8q0 6-6 6t-4 3"/>',
search:'<circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/>',
scan:'<path d="M8 3H3v5m13-5h5v5m0 8v5h-5m-8 0H3v-5"/><circle cx="12" cy="12" r="4"/>',
copy:'<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M15 5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2"/>',
expand:'<path d="M8 4H4v4m12-4h4v4m0 8v4h-4m-8 0H4v-4"/>', closeup:'<path d="M8 4v4H4m12-4v4h4m0 8h-4v4M8 20v-4H4"/>',
term:'<path d="m4 5 7 7-7 7m9-1h7"/>',down:'<path d="m6 9 6 6 6-6"/>', x:'<path d="m6 6 12 12M18 6 6 18"/>',play:'<path d="M6.5 4.6q0-2 1.8-1L20 11q1.6 1 0 2L8.3 20.4q-1.8 1-1.8-1z" fill="currentColor" stroke-width=".6"/>',pause:'<path d="M8 5v14M16 5v14" stroke-width="3.5"/>',menu:'<path d="M3 6h18M3 12h18M3 18h18"/>',code:'<path d="m7 7-5 5 5 5M17 7l5 5-5 5M14 4l-4 16"/>',
download:'<path d="M12 2v13m-5-5 5 5 5-5M3 15v4q0 2 2 2h14q2 0 2-2v-4"/>',
check:'<path stroke-width="2.3" d="m5 12 4 4L19 6"/>',
bt:'<path d="M6 6l12 12-6 4V2l6 4L6 18"/>',pulse:'<path d="M2 12h5l3-9 4 18 3-9h5"/>',pointer:'<path d="m4 3 16 7-7 3-3 7zM13 13l7.5 8"/>',
camera:'<path d="M2 8q0-2 2-2h3l2-3h6l2 3h3q2 0 2 2v10q0 2-2 2H4q-2 0-2-2z"/><circle cx="12" cy="13" r="4"/>',
band:'<rect x="7" y="1.5" width="10" height="21" rx="5"/>',
round:'<circle cx="12" cy="12" r="7.5"/><path d="m8 5 1-3h6l1 3M8 19l1 3h6l1-3"/>',
square:'<rect x="5.5" y="4.5" width="13" height="15" rx="3"/><path d="M8 4.5v-3h8v3M8 19v3h8v-3"/>'
};
const icon=k=>'<svg class="icon i-'+k+'" aria-hidden="true" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">'+icons[k]+'</svg>';
$$('[data-i]').forEach(el=>el.outerHTML=icon(el.dataset.i));
function links(){
  $$('[data-doc]').forEach(a=>{a.href=doc(a.dataset.doc);a.target='_blank';a.rel='noopener'});
  $$('[data-binary]').forEach(a=>a.href=repo+'/releases/download/v0.3.2/'+a.dataset.binary);
}
links();
const put=(el,v)=>$(el).textContent=v;
const cssMotion = matchMedia('(prefers-reduced-motion: reduce)')

function menus(ignore) {
  for (const btn of all('.menu > button')) {
    if (btn === ignore) continue
    btn.setAttribute('aria-expanded', 'false')
    btn.nextElementSibling.hidden = true
  }
}
function navOpen(open) {
  const trigger = $('#hamb')
  trigger.setAttribute('aria-expanded', open)
  trigger.setAttribute('aria-label', open ? '收起导航' : '展开导航')
  trigger.innerHTML = icon(open ? 'x' : 'menu')
  $('#nav').classList.toggle('on', open)
}
$('#hamb').onclick = event => {
  event.stopPropagation()
  menus()
  navOpen(!$('#nav').classList.contains('on'))
}
for (const btn of all('.menu > button')) {
  btn.onclick = () => {
    menus(btn)
    const panel = btn.nextElementSibling
    panel.hidden = !panel.hidden
    btn.setAttribute('aria-expanded', !panel.hidden)
  }
}

let toastClock
function toast(message) {
  const el = $('#toast')
  const dialogs = $$('dialog[open]')
  const owner = dialogs.at(-1) || document.body
  owner.append(el)
  el.textContent = message
  el.classList.add('show')
  clearTimeout(toastClock)
  toastClock = setTimeout(() => el.classList.remove('show'), 1800)
}

async function copy(btn) {
  const target = document.getElementById(btn.dataset.copy)
  const text = target.textContent
  let copied = false
  try {
    await navigator.clipboard.writeText(text)
    copied = true
  } catch {
    const textarea = document.createElement('textarea')
    textarea.value = text
    textarea.style = 'position:fixed;top:0;opacity:0'
    ;(btn.closest('dialog') || document.body).append(textarea)
    textarea.select()
    try { copied = document.execCommand('copy') } catch {}
    textarea.remove()
    btn.focus({preventScroll:true})
  }
  if (copied) {
    const old = btn.innerHTML
    btn.innerHTML = icon('check') + (btn.dataset.copied || '')
    btn.disabled = true
    setTimeout(() => {
      btn.innerHTML = old
      btn.disabled = false
    }, 1400)
  } else {
    if (target.id === 'setupPrompt' && target.hidden) $('#togglePrompt').click()
    const sel = window.getSelection()
    const range = document.createRange()
    range.selectNodeContents(target)
    sel.removeAllRanges()
    sel.addRange(range)
    toast('请手动复制选中的内容')
  }
}

document.addEventListener('click', event => {
  const node = event.target
  if (!node.closest('.menu') || node.closest('a')) menus()
  if ($('#nav').classList.contains('on') && (!node.closest('nav') || node.closest('a'))) navOpen(false)
  const button = node.closest('button')
  if (button?.dataset.copy) copy(button)
  if (button?.dataset.guide) showGuide(button.dataset.guide)
  if (button?.dataset.shotFile) {
    const title = button.dataset.title || button.textContent
    showPhoto(button.dataset.shotFile, title, button.dataset.shotFile !== 'flight-p67.png')
  }
  if (node.closest('.close, dialog a[href^="#"]')) node.closest('dialog').close()
  if (node.matches('dialog')) {
    const r = node.getBoundingClientRect()
    if (event.clientX < r.x || event.clientY < r.y || event.clientX > r.right || event.clientY > r.bottom) node.close()
  }
})
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && !$('dialog[open]')) {
    menus()
    navOpen(false)
  }
})

function showPhoto(file, name, wide = false) {
  const photo = $('#photo')
  const image = $('#fullShot')
  photo.classList.toggle('widePhoto', wide)
  put('#photoLabel', name)
  image.onload = () => put('#photoLabel', name + ' · ' + image.naturalWidth + ' × ' + image.naturalHeight)
  image.alt = name
  image.src = 'assets/' + file
  $('#originalShot').href = image.src
  photo.showModal()
}

function device(kind,img,title=''){
  const model={round:'s5',redmi:'redmi',square:'pro',band:img.includes('n66')?'band':'band10'}[kind];
  return '<div class="device" data-model="'+model+'"><div class="round-body"><div class="bezel"></div></div><div class="belt"></div><div class="case"><div class="glass"><img draggable="false" alt="'+title+'" src="assets/'+img+'.png"></div></div></div>'
}

function switchPanel(controls, panels, onSelect) {
  const buttons = all('[' + controls + ']')
  for (const button of buttons) button.onclick = () => {
    const key = button.getAttribute(controls)
    for (const item of buttons) item.setAttribute('aria-pressed', item === button)
    for (const panel of all('[' + panels + ']')) panel.hidden = panel.getAttribute(panels) !== key
    onSelect?.(key)
  }
}

// The MCP server runs on the developer's computer. These examples are not executed by the page.
function mcpParams(name, args) {
  return JSON.stringify({name, arguments: args}, null, 2)
}

// Set this to the dedicated distribution URL once available. Until then the
// copied instructions use the repository's current guide, independent of the site host.
const coreReleaseUrl = ''
function setupInstructions() {
  const source = coreReleaseUrl ? '从 ' + coreReleaseUrl + ' 获取' : '按仓库当前安装指南获取'
  return `请直接为当前 AI 编程助手安装并配置 VelaLab，完成后验证是否可用。

先阅读 ${repo} 中的 docs/GETTING-STARTED.md、skills/README.md 和 docs/EMULATOR-MCP.md。检查本机系统、处理器架构、客户端和已安装组件，复用已有安装，保留其他配置和本地改动。

1. ${source}适合本机的 VelaLab Core 并安装，确保能运行 velalab 和 velalab-mcp。
2. 将仓库 skills/ 下的 velalab、velalab-quickapp、velalab-watchface、velalab-canopus 四个目录完整安装到当前助手的 Skills 目录。
3. 在当前助手中注册名为 velalab 的本地 MCP 服务。使用 stdio，启动命令为 velalab-mcp，参数留空。若客户端找不到命令，改用绝对路径。
4. 运行 velalab --version，检查四个 Skills 能否加载，再通过 MCP 调用 emulator_instances，参数为 {"action":"list"}。空列表也表示连接成功，无需创建设备。

请报告版本、安装路径和各项验证结果。如需重启客户端或缺少权限，说明尚未完成的步骤。`
}

function showGuide(key) {
  const dialog = $('#guide')
  const content = $('#guideText')
  put('#guideTitle', {start:'快速开始', ai:'接入 AI 助手', calls:'Codex 与 VelaLab 的调用过程'}[key])
  content.replaceChildren($('#tpl-' + key).content.cloneNode(true))
  for (const node of all('#guideText [data-i]')) node.outerHTML = icon(node.dataset.i)
  links()
  if (key === 'ai') {
    const prompt = $('#setupPrompt')
    const toggle = $('#togglePrompt')
    prompt.textContent = setupInstructions()
    toggle.onclick = () => {
      prompt.hidden = !prompt.hidden
      toggle.setAttribute('aria-expanded', !prompt.hidden)
      toggle.textContent = prompt.hidden ? '查看提示词' : '收起提示词'
    }
  }
  if (key === 'calls') {
    put('#faceCommand', mcpParams('device_watchface', {instance:'band', action:'install', path:'/work/dist/main.face'}))
    put('#shotCommand', mcpParams('device_screenshot', {instance:'band'}))
  } else {
    switchPanel('data-tutorial', 'data-source')
    $('#guideText [data-tutorial="' + (key === 'start' ? 'ux' : 'vwf') + '"]').click()
  }
  $$('#guideText .copyable').forEach((el, i) => {
    el.querySelector('code').id = 'cmd' + i
    el.insertAdjacentHTML('beforeend', '<button data-copy="cmd'+i+'" class="lite" aria-label="复制代码">'+icon('copy')+'</button>')
  })
  dialog.showModal()
  dialog.scrollTop = 0
}

const commonDevices = [
  ['o66', 'band', 'o66-face'],
  ['p62', 'round', 'flight-p62'],
  ['p67', 'square', 'p67-face']
]
for (const [id, kind, photo] of commonDevices) {
  const index = deviceCatalog.findIndex(m => m.boards[0].id === id)
  const name = deviceCatalog[index].name
  const btn = document.createElement('button')
  btn.type = 'button'
  btn.innerHTML = device(kind, photo)
  btn.setAttribute('aria-label', '选择' + name)
  btn.dataset.catalogIndex = index
  btn.title = name
  btn.onclick = () => {
    $('#model').value = String(index)
    selectModel()
  }
  $('#lineup').append(btn)
}

function choices(selector,items,label){
  $(selector).replaceChildren(...items.map((item,i)=>new Option(label(item),String(i))))
}
function model(){return deviceCatalog[+$('#model').value]}
function board(){return model().boards[+$('#variant').value]}
function selectModel(){
  for (const b of all('[data-catalog-index]')) b.setAttribute('aria-pressed', b.dataset.catalogIndex === $('#model').value)
  put('#resolution',model().screen+' 像素')
  choices('#variant',model().boards,b=>b.label)
  selectBoard()
}
function selectBoard(){
  choices('#firm',board().versions,v=>v)
  selectVersion()
}
function selectVersion(){
  const b=board(),version=b.versions[+$('#firm').value]
  put('#createCmd','velalab emulator create '+b.id+'@'+version+' lab --debug-service enabled --setup zh_CN\nvelalab device lab start')
  put('#deviceNote',b.note||'安装核心后，在终端运行以上命令。首次创建会下载固件，后续开机只需运行第二行。')
  $('#deviceNote').classList.toggle('notice',!!b.note)
}
choices('#model',deviceCatalog,m=>m.name)
$('#model').value=String(deviceCatalog.findIndex(m=>m.name==='小米手环 10'))
$('#model').onchange=selectModel
$('#variant').onchange=selectBoard
$('#firm').onchange=selectVersion
selectModel()

// The VWF example uses the original sky.svg curve and symbol.
const curve=$('#flight'), total=curve.getTotalLength()
let second=24, playing=!cssMotion.matches
function plot(){
  const at=total*second/59
  const a=curve.getPointAtLength(at), b=curve.getPointAtLength(Math.min(at+.1,total)), c=curve.getPointAtLength(Math.max(at-.1,0))
  const angle=Math.atan2(b.y-c.y,b.x-c.x)*180/Math.PI
  $('#aircraft').setAttribute('transform','translate('+a.x+' '+a.y+') rotate('+angle+')')
  $('#flown').setAttribute('stroke-dasharray',at+' '+(total+1))
  $('#seconds').value=second
  $('#seconds').setAttribute('aria-valuetext',second+' 秒')
  put('#secondValue',String(second).padStart(2,'0')+' / 59')
}
function motion(on){
  playing=on
  $('#motion').innerHTML=icon(on?'pause':'play')
  $('#motion').title=on?'暂停航行动画':'播放航行动画'
  $('#motion').setAttribute('aria-label',$('#motion').title)
}
$('#motion').onclick=()=>motion(!playing)
$('#seconds').oninput=e=>{motion(false);second=+e.target.value;plot()}
motion(playing)
plot()
setInterval(()=>{if(playing&&!document.hidden&&!$('#seconds').closest('[hidden]')){ second=(second+1)%60; plot() }},1000)

const displays = {
  round:['round', 'flight-p62', '小米 Watch S5 46mm'],
  square:['square', 'flight-p67', '小米手环 10 Pro'],
  pill:['band', 'flight-n66', '小米手环 9']
}
switchPanel('data-vwf', 'data-vwfpanel', key => {
  if (key === 'path') {
    $('#vwfNote').innerHTML = '拖动秒值，观察 <code>{second}</code> 怎样控制图形沿 SVG 路径移动。'
  } else {
    put('#vwfNote', '根据屏幕形状和宽度选择布局。圆表和方屏横排时分，窄屏手环分两行显示。')
  }
})
for (const button of all('[data-target]')) button.onclick = () => {
  const target = button.dataset.target
  for (const item of all('[data-target]')) item.setAttribute('aria-pressed', item === button)
  const [kind, img, name] = displays[target]
  $('#targetShot').innerHTML = device(kind, img, name)
  put('#targetCode', target === 'pill'
    ? '<text media="(shape:pill)" class="clock">{hour24:D2}</text>\n<text media="(shape:pill)" class="clock minutes">{minute:D2}</text>'
    : '<text media="(min-width:300px)" class="clock">\n  {hour24:D2}:{minute:D2}\n</text>')
}
$('[data-target]').click()
switchPanel('data-script', 'data-scriptpage', key => {
  $('#copyScript').dataset.copy = key === 'python' ? 'pythonSample' : 'shellSample'
})
