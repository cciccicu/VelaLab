// Coordinates belong to the PulsePad fixtures, not to the SDK or a model.
// Reject unknown layouts before starting the compiler or installing an app.
import { Controller } from '../controller.mjs'
import { input, miwearPointer } from '../input.mjs'
import { profile } from '../profile.mjs'

export function pulseLayout({ width, height }) {
  const points = {
    '336x480': { one: { x: 66, y: 164 }, stats: { x: 225, y: 365 }, exit: { x: 168, y: 332 } },
    '466x466': { one: { x: 93, y: 132 }, stats: { x: 314, y: 408 }, exit: { x: 233, y: 360 } }
  }[`${width}x${height}`]
  if (!points) throw new Error('测试坐标需要 336×480 或 466×466 的开发设备')
  return points
}

export async function withPulseInput(session, run) {
  const points = pulseLayout(session.device.screen)
  const xms = profile(session.device.image.id).manager === 'xms'
  const channel = xms ? await miwearPointer(session) : new Controller(session)
  try {
    const touch = xms ? channel : await input(channel)
    return await run({
      one: (duration = xms ? 180 : 300) => touch.tap(points.one, { duration }),
      stats: () => touch.tap(points.stats, { duration: 300 }),
      exit: () => touch.tap(points.exit, { duration: 350 })
    })
  } finally {
    channel.close()
  }
}
