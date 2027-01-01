[VelaLab](../README.md) / [文档](README.md) / 快应用

# 开发和调试 Vela 快应用

用仓库里的[专注钟](../examples/quickapp/focus/)试一次完整的修改。先在手表上跑起五分钟倒计时，再把它改成十秒，看看倒计时结束时按钮和标题怎样变化。

## 在 VS Code 中运行示例

先[安装 VelaLab 核心和 VS Code 扩展](GETTING-STARTED.md#安装)，准备好 Node.js 和 npm。扩展可以直接运行模拟器，无需打开独立的桌面窗口。

1. 在 VS Code 里用「文件 → 打开文件夹」打开 `examples/quickapp/focus`。确认工作区受信任后，点活动栏的 VelaLab 图标，在「工程」中找到 `focus`。扩展只识别工作区根目录，直接打开整个仓库找不到这个示例。
2. 右键 `focus`，选择「检查和安装工具链…」。如果缺少 AIoT Toolkit，点「安装所需工具」。多个工程可以共用它，专注钟无需单独运行 `npm install`。
3. 在「设备」里选一台已有设备，或点 **＋**，选择「真机固件模拟器」。要复现下图，选 REDMI Watch 5 eSIM 和固件 `3.110.078`，保留默认名称，选择「使用缓存或下载固件」。
4. 把鼠标移到 `focus` 行，点「构建并运行」。设备关机时按提示开机。右侧预览出现 **05:00** 后，点「开始」，再试试「暂停」和「继续」。

![VS Code 中编辑专注钟并在 REDMI Watch 5 eSIM 上运行](screens/vscode-focus.png)

## 把五分钟改成十秒

打开 [src/pages/index/index.ux](../examples/quickapp/focus/src/pages/index/index.ux)，把 `<script>` 开头的 `const duration = 5 * 60 * 1000` 改为

```js
const duration = 10 * 1000
```

再点一次「构建并运行」。首页应显示 **00:10**。点「开始」，倒计时归零后标题变为「已完成」，按钮变为「再来」。点「重置」应回到 **00:10**。

如果状态栏仍显示「纯文本」，先检查 VelaLab 扩展是否已在当前工作区启用。扩展为 `.ux` 注册了「Vela 快应用」语言模式，复用 VS Code 的 HTML 语法规则。

想看数字占了多大地方，在预览中右键点击时间，再展开「控件树」中的选中项查看边界。构建失败时看「输出 → VelaLab」，应用启动后退出则打开底部的「设备日志」，查看[快应用日志](CLI.md#从快应用日志定位错误)。

## 从命令行运行

在 `focus` 目录打开终端。已有工具链和运行中的设备时，执行 `velalab emulator list`，用已有实例的标识替换下文的 `redmi5`，直接从构建开始。

第一次使用时，先安装工具链，创建一台实例标识为 `redmi5` 的设备并开机。

```sh
velalab toolchain install quickapp
velalab emulator create o65m@3.110.078 redmi5 --debug-service enabled --setup zh_CN
velalab device redmi5 start
```

构建后，用文件路径安装 RPK，再用 [src/manifest.json](../examples/quickapp/focus/src/manifest.json) 中的包名启动应用。

```sh
velalab build
velalab device redmi5 quickapp install dist/org.velalab.focus.debug.1.0.rpk
velalab device redmi5 quickapp launch org.velalab.focus
```

改完代码后重新构建并安装。如果旧应用还在运行，执行 `velalab device redmi5 quickapp restart org.velalab.focus`，让它重新加载新包。

## 调试手机通信

打开另一个示例[「传个信」](../examples/quickapp/README.md#传个信)，用 [Python 脚本](../examples/quickapp/ping/phone.py)模拟手机。点「发给手机」，等手表显示 **Pong**。如果一直在等待，可用 [Interconnect 消息记录](CLI.md#调试-interconnect)核对请求和回复的序号。
