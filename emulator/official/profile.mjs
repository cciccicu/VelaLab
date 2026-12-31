// SDK folder ids are translated only here. Manager, application root,
// Inspector transport and boot evidence must belong to the selected image.
// Both package roots can exist in a single Miwear image.
const boot = /booting completed|Boot completed/
const v5 = { appDir: '/data/app', inspector: 'mqtt', boot }
const v4 = { appDir: '/data/quickapp/app', inspector: 'direct', boot }
const profiles = new Map([
  ['vela-watch-5.0', { ...v5, manager: 'ams' }],
  ['vela-miwear-watch-5.0', { ...v5, manager: 'xms' }],
  ['vela-miwear-watch-5.0-beta', { ...v5, manager: 'xms', experimental: true }],
  ['vela-pre-4.0', { ...v4, manager: 'vapp', boot: /NSH/ }],
  ['vela-release-4.0', { ...v4, manager: 'xms' }]
])

export function profile(id) {
  const selected = profiles.get(id)
  if (!selected) throw new Error(`没有适配此官方镜像 ${id}`)
  return Object.freeze(selected)
}

export const dpi = [120, 140, 160, 180, 213, 240, 280, 320, 340, 360, 400, 420, 440, 480, 560, 640]

export function screenFor(id, settings = {}) {
  const { manager } = profile(id)
  const { width = 466, height = 466, shape = 'circle', density = 320,
    flavor = 'watch', radius = 0 } = settings
  if (![width, height].every(n => Number.isInteger(n) && n > 100 && n < 800)) {
    throw new RangeError('官方模拟器的宽高应为 101 到 799 像素')
  }
  if (!dpi.includes(density)) throw new RangeError(`不支持的 DPI ${density}`)
  if (!['watch', 'band'].includes(flavor)) throw new Error(`未知穿戴设备类型 ${flavor}`)
  if (!['rect', 'circle', 'pill-shaped'].includes(shape) || (shape === 'circle' && width !== height)) {
    throw new Error('圆屏应为正方形，矩形或胶囊屏请指定 rect 或 pill-shaped')
  }
  if (!Number.isInteger(radius) || radius < 0 || radius * 2 > Math.min(width, height) ||
      (shape !== 'rect' && radius !== 0)) {
    throw new RangeError('仅矩形屏可以指定圆角，半径不能超过短边的一半')
  }
  if (manager === 'xms' && (width !== 466 || height !== 466 || shape !== 'circle' || flavor !== 'watch')) {
    throw new Error('官方 Miwear 镜像仅支持 466×466 圆屏手表')
  }
  return { width, height, shape, density, flavor, radius }
}
