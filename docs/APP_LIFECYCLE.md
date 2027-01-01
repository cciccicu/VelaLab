# 原厂快应用的退出与重启

## 哪个信号能证明退出

- 伴侣的应用列表能确认安装登记。`launch_app` 使用原厂伴侣协议，请求入队和任务出现分开。重启先核对伴侣与登记，退出原任务，必要时唤醒，再启动并等待同次开机的新任务。首帧另查画面或控件。
- Guest Tools 在 `/proc` 按完整包名核对任务。停止前须唯一匹配，重启、同包任务更换、同名歧义和通信错误均中止当前操作。整个流程不发进程信号。原厂快应用会与其他功能共用 miwear 进程。
- 日志中的 `show`、`hide` 和最近页面仅说明接收到的事件。原任务仍在时，页面隐藏或屏幕关闭都不能作为停止成功的依据。独立服务也不随某个页面的生命周期统一管理。

## 卸载回读中断

伴侣的 `uninstall_app` 只把一条卸载请求放入本机发送队列。请求前先确认清单中有目标包，入队后用原厂应用清单确认移除。若回读断连、复位或超时，保留原错误码，并在原因中说明该包的卸载已入队、移除尚未确认。此时没有设备成功回执。后续应先查看清单，不应根据错误自动再次卸载。

Linux 手环 9 `n66@3.1.32`，安装 PulsePad 后，从独立调试会话查询 `/data/quickapp/app`。在请求卸载后约 539 毫秒观察到程序目录已消失，约 550 毫秒时[暂停本次运行](PAUSE.md)，阻止首次清单回读。13.087 秒后操作返回 `Timeout`，说明 `org.velalab.pulsepad` 的卸载已入队，`receipt` 为空。显式继续同一代次并单独查询应用清单，确认目标包已不在其中。无干预的独立实例完成安装、首页、Stats、重启、停止和卸载。

## 设备侧

[Profile](../emulator/src/guest/profile.rs) 按校验过的 AP 选定单一路径。只在调试服务中装入按包名退出的固件绑定。原厂 `QAPP_EVENT_REQ_EXIT` 处理程序先通过包名查询页面，再以非零页面标识请求正常结束。识别入口时核对请求分发、包名参数、结果写入位置和随后对结束函数的调用。不能把另一份固件的地址直接套用到相邻版本。

[页面解析](../emulator/guest/abi.rs)有两种已核对的调用方式。保留完整解析函数时，由它写入请求的第二个字。编译器将该函数内联的版本由 UI 线程在当次回调中读取原厂页面服务，从服务表第 21 或 22 项（按 0 起算）取查询函数，读取结果对象偏移 0x14 的页面标识。表项随固件绑定选择，服务、查询函数或页面缺失均不提交退出。宿主和 Guest Tools 需要配套重建。

1. [宿主](../emulator/src/guest/apps/named.rs) 先等页面可寻址。新任务可能先于页面注册出现。再次核对同一 PID 后才提交一次退出。
2. [原生服务](../emulator/guest/dispatch.rs) 在原厂 UI 线程同一次回调中重新解析包名，只有标识非零才提交正常结束。零有关闭当前页的语义，严禁传给结束函数。宿主不能提供标识、指针或事件内容。迟到的回调只访问常驻工作区。
3. 服务应答说明当时查到了目标页。宿主持续核对原 PID，直到确认该包没有任务。请求超时也不重发，不发送手势或重启设备。通信中断时请求可能已生效，调用方应先重新查询任务。
4. 只有显式配置为 `Foreground` 的受限固件使用[独立的前台操作](../emulator/src/guest/apps/foreground.rs)。即使伴侣不能启动应用，设备上仍可能有已存在的本地任务，公开的 `stop_app` 仍需处理这些任务。此时需要页面证据，拦截返回或日志不足都可能阻止退出。允许伴侣启动的固件必须通过按包退出绑定检查。请求一旦选定路径，失败就保留原始结果，不改用另一种操作。两种机制均不提供任意后台切换。

## 固件复位与重启请求

同一 QEMU 会话可经历多次固件开机。`restart_app` 在查伴侣登记前取本次开机代次，拿到 Guest Tools 握手后再核对一次。重启过程内的唤醒和启动沿用这一代次。管理进程在发送输入、等待蓝牙就绪前检查，等待期间继续观察复位。确认新任务时还会比较 Guest Tools 的启动记录。

检测到过期请求时返回 `SessionChanged`，保留已确认的步骤。若退出后发生复位，调用方可能只看到 `Stopped`。复位不能撤回已发送的触摸或蓝牙消息。管理进程尚未收到复位事件的短暂窗口也仍然存在。应重新查询任务和开机代次，底层不代为重试。普通会话不会永久绑定旧代次。

私有伴侣请求增加可选代次。手动合入时，请让客户端及管理进程来自同一次构建。已运行的旧进程不会被自动替换。

## 可复现实验

使用独立的已配对测试实例，启用调试服务。以下为 Linux 下的临时工程，源工程保持不变。使用 AIoT Toolkit 2.0.5，生成开发包。

```bash
fixture=$(mktemp -d)
cp -r tests/fixtures/quickapp/pulsepad/{package.json,src} "$fixture/"
(
  cd "$fixture"
  sed -i 's/org.velalab.pulsepad/org.velalab.backguard/g;s/PulsePad/BackGuard/g' src/manifest.json
  sed -i 's/PulsePad/BackGuard/g' src/pages/index/index.ux
  sed -i '/export default {/a\  onBackPress() { return true },' src/pages/index/index.ux
  sed -i "/export default {/a\\  onBackPress() { this.tail = 'Blocked'; return true }," src/pages/stats/stats.ux
  npm install
  npm exec -- aiot build
)
export VELALAB_TEST_DEVICE=lab9
./bin/velalab device "$VELALAB_TEST_DEVICE" quickapp install "$fixture/dist/org.velalab.backguard.debug.1.0.rpk"
cargo test --locked -p velalab-emulator --lib stock_named_exit_with_intercepted_back -- --ignored --nocapture
./bin/velalab device "$VELALAB_TEST_DEVICE" quickapp remove org.velalab.backguard
```

测试把亮屏时长设为 30 秒，等待固件发布，然后进入第二页 Stats，主动右滑一次并等待该页显示 `Blocked`。它检查原 PID 仍在，对不存在的包名直接测试设备侧拒绝关闭当前页，再重启、停止并重复停止。亮屏时长不会自动还原。

Linux x86_64、原厂固件的实测记录如下，任务号仅为本次观察值。

| 设备 | 页面及任务结果 |
|---|---|
| n66 3.1.32 | 第二页拦截返回，PID 71 → 76 → 已停止，再停为 AlreadyStopped。另一次在息屏且仍有同名任务时确认退出。 |
| q66 4.100.230 | 第二页显示 Blocked，PID 95 → 108，回到首页后可停止。查不到另一应用的页面时，前台 PulsePad 的 PID 116 保持不变。 |

实测切换快应用时，原任务可能已被固件自行结束。以上未证明两款应用能持续同时驻留，也未证明可任意恢复独立后台微服务。其他预设按固件矩阵分别验收。

### 在同一会话内复位

需要允许复位的独立测试实例，启用调试服务和开发初始化。上例安装 BackGuard 后、卸载前单独执行下列测试。测试会向当前实例发送一次 QMP `system_reset`。

```bash
cargo test --locked -p velalab-emulator --lib restart_rejects_previous_firmware_boot -- --ignored --nocapture
```

实验把正常退出和后续请求分开，在中间显式复位，避免让测试依赖恰好发生的时序竞争。先验证旧代次的启动请求在新一代开机期间就会被拒绝，再在系统就绪后分别检查旧代次的唤醒、启动和完整重启。最后通过原会话重新发起正常重启，查看页面并停止应用。

Linux x86_64、手环 11 `q66@4.100.179`、BackGuard 1.0 的对照中，安装回读 8 文件共 35365 字节。息屏且没有任务时重启，观察到 PID 83，随后首页显示 `BackGuard / 0`，控件树 138 个节点。另一次让应用自然息屏，查询时仍有同包任务 PID 95，最后事件为 background。重启后 PID 108，首页显示同样的文字，最后事件为 foreground，随后按包退出成功。

同一实例中，拦截返回测试先看到 `Blocked`，PID 115 → 127，回到首页并停止。复位测试先启动 PID 140，正常退出后发送一次复位，记录为 `host-qmp-system-reset`。会话标识不变，开机代次 0 → 1。在第 1 代启动中，旧代次的启动请求在 5 秒限制内返回 `SessionChanged`。就绪后旧代次唤醒、启动和重启均返回相同错误，重启已完成步骤为空，未见同包任务。用原会话重新发起重启得到 PID 76，读到首页后正常退出。另行卸载并回读，包列表为空，正常关机。

## Watch S5 41 mm

大陆版三个原厂 AP 的按包名退出走同一消息循环调用约定。4.101.020 和 4.101.026 的原厂处理函数位于 PSRAM 的 `0x18213d84`，按名查询和结束入口分别是 `0x18213978` 和 `0x18212d24`。4.101.038 对应 `0x182144b0`、`0x18213fe0`、`0x1821338c`。宿主仍逐版核对完整 AP 摘要。

Linux 新建三个实例运行 [guest_matrix 交互检查](GUEST_RESULTS.md)。按上述顺序分别在 148.40、150.50、205.77 秒完成原厂初始化，均读取 66 节点、6 个表盘并切换恢复。点击 PulsePad 的 3，进入 Stats 后按包名重启，PID 分别从 295 变为 296、295 变为 296、269 变为 270。三次均核对了新任务，随后停止和卸载通过。这里验证的是大陆版。国际版 [4.201.050 的注册限制](DEVICE-STABILITY.md)发生在页面启动之前。

## Watch S4 国际版与 REDMI Watch 5 eSIM

这四份原厂 AP 均由系统消息循环取页面服务，按完整包名查找并正常结束任务。页面服务入口和实例指针位置分别登记。首次配对、系统画面和应用退出相互独立。原厂配对提示挡住页面的早期结果见[首配对照](DEVELOPMENT_SETUP.md#如何确认一次配对)。

使用 Linux x86_64 新实例和 PulsePad，首页点击后进入 Stats，再从第二页重启。四次均确认 PID 已变更，正常退出，卸载后清单中无该包。

| 设备 | 版本 | 首次 PID | 第二次 PID |
| --- | --- | ---: | ---: |
| `o62gl` | 5.4.2 | 172 | 173 |
| `o65m` | 3.110.078 | 274 | 275 |
| `o65m` | 3.110.075 | 274 | 275 |
| `o65m` | 3.110.029 | 275 | 276 |

[固件目录导出](../scripts/firmware/README.md)中，允许通过伴侣发起快应用启动的组合均已登记按包名退出入口。固件仍可能拒绝具体包名的启动请求。标记为 `launch_crash` 或 `no_service` 的组合仍可查询现有任务，未据此推断它们能启动或正常退出。实际执行结果按设备与版本单列。
