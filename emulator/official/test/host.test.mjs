import assert from 'node:assert/strict'
import path from 'node:path'
import test from 'node:test'
import { host, runtimeBinary } from '../host.mjs'

test('pair the SDK executable, private adb and native extractor by host', () => {
  const linux = host('linux', 'x64')
  const windows = host('win32', 'x64')
  const archive = 'download path/file.zip'
  const folder = 'runtime location'
  assert.equal(runtimeBinary(linux.id), 'emulator')
  assert.equal(runtimeBinary(windows.id), 'emulator.exe')
  assert.equal(linux.adb, 'linux/adb')
  assert.equal(windows.adb, 'win/adb.exe')
  assert.deepEqual(linux.extract(archive, folder), ['unzip', ['-q', archive, '-d', folder]])
  assert.deepEqual(windows.extract(archive, folder), ['tar.exe', ['-xf', archive, '-C', folder]])
  assert.throws(() => host('linux', 'arm64'), /未适配/)
  assert.throws(() => host('darwin', 'x64'), /未适配/)
})

test('check the Linux registration path and pid before reading the descriptor', () => {
  const linux = host('linux', 'x64')
  const home = path.resolve('a test device')
  const file = path.join(home, 'run', 'avd', 'running', 'pid_12.ini')
  assert(linux.registration(home, 12, file))
  assert(!linux.registration(home, 44, file))
  assert(!linux.registration(home + '-other', 12, file))
  assert(!linux.registration(home, 12, file + '.backup'))
})

test('recognize only Windows SDK registration names under avd/running', () => {
  const windows = host('win32', 'x64')
  const home = 'C:/My device'
  const file = home + '/Temp/avd/running/pid_200.ini'
  assert(windows.registration(home, 12, path.win32.normalize(file)))
  assert(!windows.registration(home, 12, 'relative/avd/running/pid_200.ini'))
  assert(!windows.registration(home, 12, file.replace('pid_200', 'config')))
  assert(!windows.registration(home, 12, file.replace('/avd/', '/unrelated/')))
  assert(!windows.registration(home, 12, file + '.backup'))
})
