// Public FDS releases selected by @aiot-toolkit/emulator 2.0.5, 2.0.6-beta.29
// and velajs-mcp 0.0.13 (the separate Miwear beta). The SDK's versions.json
// does not identify the per-image builds. Never silently select a newer build.
const origin = 'https://vela-ide.cnbj3-fusion.mi-fds.com/vela-ide'

function runtime(platform, version, bytes, sha256) {
  return {
    kind: 'emulator', id: platform, version, bytes, sha256,
    url: `${origin}/emulator/v${version}/${platform}.zip`
  }
}

function image(id, version, bytes, sha256) {
  return {
    kind: 'system-images', id, version, bytes, sha256,
    url: `${origin}/system-images/${id}/${version}/${id}.zip`
  }
}

export const catalog = Object.freeze([
  runtime('linux-x86_64', '0.1.0', 198217591,
    'f4dd0e77a317ed1ea937ec7e9fc64f87dd14ef23bb4158b3463ff6270245d6a6'),
  runtime('windows-x86_64', '0.1.0', 333196663,
    'c4cf7af67ac37d404a312181ea8b80ace93f904002bebe97c96636b1efd8f034'),
  runtime('linux-x86_64', '0.2.0', 394156057,
    '22cc2177546d7aa224e2c39be48bd44d68c9a3a4e1c695f6a3a3ac2cd7fd312d'),
  runtime('windows-x86_64', '0.2.0', 640713469,
    'cfc88677588421c3f291e054edb583acec9567ff8a828c9be0a9f74ad745a89e'),
  image('vela-watch-5.0', '20250716', 220508824,
    '2fb0626ed573fb8ae0ffc3926459d21586d0378890c6ebee7a5cf1922498a590'),
  image('vela-miwear-watch-5.0', '20250716', 383322125,
    'bc44e9867ff438774c46c411f75313ad65b01cbbf58ee975b322c436e2be8fef'),
  image('vela-watch-5.0', '20261106', 228295782,
    'a6edb8e8efc1fc7a8c1886c8f18c396811e4027f5d512fb1897a739908eff4ac'),
  image('vela-miwear-watch-5.0', '20261106', 425621955,
    '7af3cc439a1214b71c864a177b994f59797f9a4ce67702035d1ef361094a1a4d'),
  image('vela-pre-4.0', '20250225', 221529710,
    'fd2c184a27da5a2ca73ab46704ae96ba6434e36fae1feb49994d6ca788eb6b31'),
  image('vela-release-4.0', '20250526', 285920619,
    'fa9a0498c46f76230f9f9b3797e62b2bc26035d82bf51439df92c669d1187756'),
  image('vela-miwear-watch-5.0-beta', '20260717', 425768457,
    '5d947afbe0e625c6270c2341975fa52398627090db8cc9d18e3a421841624255'),
  {
    kind: 'modem_simulator', id: 'modem_simulator', version: '0.0.3',
    bytes: 8500, sha256: 'd0036e578f26376bcf25ade047927f8211d6a3d0e3b36acdd1f0a9e81e3b8248',
    url: `${origin}/modem_simulator/v0.0.3/modem_simulator.zip`
  }
].map(Object.freeze))

export function release(id, version) {
  const match = catalog.find(entry => entry.id === id && entry.version === version)
  if (!match) throw new Error(`官方 SDK 未登记该版本 ${id}@${version}`)
  return match
}
