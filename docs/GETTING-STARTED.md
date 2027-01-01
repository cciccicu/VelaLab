[VelaLab](../README.md) / [文档](README.md)

# 第一次使用 VelaLab

下面用小米手环 10 跑一个显示 **Hello Vela** 的快应用，再装一张自己的表盘。全程在电脑上完成，无需连接手环或手机。已有 `.rpk` 或 `.face` 文件，可以直接[创建设备](#创建小米手环-10)。

## 安装

[一行命令安装](../README.md#从哪里开始)适合使用 CLI 或 AI 助手的开发者。新装时只安装核心组件，完成后执行 `velalab --version`。

**Linux x86_64**　脚本需要 curl、tar 和 sha256sum。预编译包以 Debian 12 为基准，运行 QEMU 需要 GLib、Pixman、zlib 和 libatomic。程序安装到 `~/.local/opt/velalab`，命令链接在 `~/.local/bin`。如果这个目录不在 PATH 中，将 `export PATH="$HOME/.local/bin:$PATH"` 写入当前 shell 的启动文件并重新打开终端。

**macOS**　同一个 [Shell 脚本](../site/install.sh)会下载对应版本的源码，在本地构建核心组件。请先按 [macOS 构建说明](BUILD.md#macos)安装依赖和 Guest Tools 编译目标。这个流程尚未在 Mac 上实测。

**Windows x64**　从 [Releases](https://github.com/cciccicu/VelaLab/releases) 查看可用版本。拿到 `VelaLab-版本-Windows-x64-Setup.exe` 后运行安装程序，保留「将 VelaLab 加入当前用户的命令搜索路径」。想跟着图形界面操作，选择「推荐安装」。

| 组件 | 什么时候需要 |
| --- | --- |
| 核心组件 | 包含完整模拟器、命令行、MCP 服务和内置表盘编译器。只用脚本或 AI 可以只装这一项 |
| VelaLab Emulator UI | 想看到设备窗口、用鼠标操作、拖入文件或打开调试面板 |
| 编辑器扩展 | 想在 [VS Code](../apps/vscode/README.md) 中构建和运行。它可以独立于图形界面安装 |
| [Python SDK](../sdk/python/README.md) | 想写自动化脚本或模拟手机通信。用运行脚本的 Python 单独安装 |

**从源码构建**　见 [Windows](BUILD.md#windows-宿主)、[Linux x86_64](BUILD.md#linux) 或 [macOS](BUILD.md#macos)。本页的命令行示例会用到 QEMU 和 Guest Tools，构建时在 Windows 加 `-Guest` 或 `-EmulatorUI`，在 Linux 和 macOS 加 `--guest` 或 `--emulator-ui`。把构建目录下的 `bin` 加入 PATH。

重新打开终端，运行 `velalab --version`。如果找不到命令，先检查当前终端是否能找到安装目录下的 `bin`。Windows 默认安装位置是 `%LOCALAPPDATA%\Programs\VelaLab`。

## 创建小米手环 10

选下面一种方式即可。窗口和命令行可以操作同一台设备，**不用创建两次**。

### 用窗口创建设备

1. 打开 **VelaLab Emulator UI**，点左栏的 **+**，选择真机固件模拟器和「小米手环 10」。
2. 保留默认配置，点「创建设备」。第一次会下载该型号的原厂全量固件。已有完整 OTA 文件时，在「高级选项」里选择本地文件。
3. 选中设备，按旁边的电源按钮。默认设置会在首次开机时自动确认虚拟配对、跳过教程并请求切换到简体中文。
4. 看到表盘后，就可以把已有的安装包拖到设备画面上。快应用装好后，按 `Ctrl+3` 打开「应用与资源」并启动它。

窗口会自动分配一个实例标识。若接下来想改用命令行，执行 `velalab emulator list`，用列表中的标识（如 `device-1`）替换后文的 `band10`。

### 用命令行创建设备

```sh
velalab emulator create o66 band10 --debug-service enabled --setup zh_CN
velalab device band10 start --debug
velalab device band10 status
```

`o66` 是小米手环 10 的[机型代号](DEVICES.md)，`band10` 是这台虚拟设备的实例标识，后面的命令都用它。`--debug-service enabled` 启用设备端调试服务，`--setup zh_CN` 允许服务在首次开机时完成初始化。`--debug` 只对这次开机生效，供终端和固件调试使用。

`create` 只执行一次。下次直接用 `start`，应用和存档都会保留。想看看当前画面，执行 `velalab device band10 screenshot screen.png`，打开当前目录里的 `screen.png`。

## 运行第一个快应用

首次准备快应用工具链需要 Node.js 和 npm。先运行 `velalab toolchain check quickapp`，如果提示尚未安装 Toolkit，执行 `velalab toolchain install quickapp`。同一套工具可以供多个工程使用。

在你平常放工程的目录打开终端。下面的命令会新建一个 `hello` 文件夹。

```sh
mkdir hello
cd hello
velalab init quickapp --id com.example.hello
velalab build
```

模板首页在 `src/pages/index/index.ux`，包名和版本在 `src/manifest.json`。按默认配置，这次构建会生成 `dist/com.example.hello.debug.1.0.rpk`。

**用窗口运行**，把这个 RPK 拖到手环上，确认安装，然后从「应用与资源」启动 `hello`。

**用命令行运行**，在刚才的 `hello` 目录执行以下命令。安装用文件路径，启动用包名。

```sh
velalab device band10 quickapp install dist/com.example.hello.debug.1.0.rpk
velalab device band10 quickapp launch com.example.hello
```

首页应该出现 **Hello Vela**。如果终端提示启动请求已入队，可以等页面出现后再截图，或在控件树中找这行字。

```sh
velalab device band10 widget-tree
velalab device band10 screenshot hello.png
```

### 改一行文字，看看效果

把 `src/pages/index/index.ux` 里的 `Hello Vela` 改成 `你好，手环`，保存后执行下面三条命令。构建成功后才继续安装。`restart` 只重启这个快应用。

```sh
velalab build
velalab device band10 quickapp install dist/com.example.hello.debug.1.0.rpk
velalab device band10 quickapp restart com.example.hello
```

接下来试试[计数器、专注钟和手机通信](../examples/quickapp/README.md)。三个例子都只用一页，先看 `index.ux` 就能了解交互。

已有官方工程时，在包含 `src/manifest.json` 的工程根目录直接执行 `velalab build`，跳过初始化。需要保留自己的构建脚本时，见[快应用工程配置](CLI.md#快应用工程)。

## 给手环换张表盘

另外打开一个终端，在 `hello` 工程外新建 `clock` 文件夹。表盘编译器随核心提供，无需安装快应用工具链。

```sh
mkdir clock
cd clock
velalab init watchface --target xmb10
velalab build
velalab device band10 watchface install dist/main.face
```

`xmb10` 是手环 10 的[表盘编译目标](../compilers/watchface/PROFILES.md)。打开 `main.vwf`，可以分别修改亮屏和息屏时钟。重新构建并安装即可更新同一张表盘。固件一般会自动切换，若仍显示旧表盘，执行 `velalab device band10 watchface list` 检查当前选中项。

更多例子见 [VWF 语法](WATCHFACE-SOURCE.md) 和[示例工程](../examples/README.md)。想写原生模块，先看 [Canopus 开发指南](CANOPUS.md)，它需要匹配具体固件版本。

## 调试和关机

| 遇到的情况 | 先做什么 |
| --- | --- |
| 屏幕黑了 | 点窗口里的「唤醒」，或执行 `velalab device band10 wake` |
| 安装后没看到应用 | 在「应用与资源」中启动，或用 `velalab device band10 quickapp list` 核对包名 |
| 应用一打开就退出 | 按 `Ctrl+2` 查看快应用日志，或执行 `velalab device band10 logs --source quickapp -n 40` |
| 首次开机停在配对页 | 未启用自动初始化的设备需要[手动确认配对](BUILD.md#首次连接) |
| 终端里找不到窗口中的设备 | 核对 `velalab emulator list` 输出的目录，以及两端是否使用相同的 [VELALAB_HOME](BUILD.md#程序与数据目录) |

关闭图形窗口后设备仍会运行。结束调试时，按设备旁的电源按钮，或运行 `velalab device band10 stop`。
