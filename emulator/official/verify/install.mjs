// A prebuilt fixture owns a temporary project. Keep it alive while its
// single device check is in flight, and reject a saved callback after exit.
export async function withProbeCheck(run, check) {
  let available = true
  let pending, failure
  const start = apps => {
    if (!available) return Promise.reject(new Error('每个测试工程只支持执行一次，且必须在回调结束前开始'))
    available = false
    pending = Promise.resolve().then(() => check(apps)).finally(() => { pending = undefined })
    return pending
  }
  try {
    return await run(start)
  } catch (error) {
    failure = error
    throw error
  } finally {
    available = false
    if (pending) {
      try {
        await pending
      } catch (error) {
        if (!failure) throw error
        throw new AggregateError([failure, error], '预编译回调和设备验证均失败', { cause: failure })
      }
    }
  }
}

// Run only with an empty test app slot and a known development build.
// A lost broker subscription must not race an in-flight start with stop.
export async function withDebugInstall(apps, inspector, file, run, { timeout = 90000 } = {}) {
  const { target } = inspector
  inspector.lifetime.throwIfAborted()
  return withInstalledApp(apps, target, file, async () => {
    inspector.lifetime.throwIfAborted()
    const after = apps.session.log.cursor
    await apps.start(target, { timeout })
    await inspector.attached({ timeout })
    return run(after)
  })
}

// Direct CDP is connected during startup, after installation. Reuse the
// same cleanup and error handling without depending on a live Inspector.
export async function withInstalledApp(apps, target, file, run) {
  const installed = await apps.install(file)
  if (installed.target !== target) throw new Error('安装结果与待调试包不一致')
  let result, failure
  try {
    result = await run()
  } catch (error) {
    failure = error
  }
  try {
    await apps.stop(target)
    await apps.uninstall(target)
  } catch (error) {
    if (!failure) throw error
    throw new AggregateError([failure, error],
      `${failure.message}。测试应用清理失败 ${error.message}`, { cause: failure })
  }
  if (failure) throw failure
  return result
}
