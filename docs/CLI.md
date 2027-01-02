# VelaLab 命令行

第一次使用请看[安装和第一个快应用](GETTING-STARTED.md)。本页示例假设 `velalab` 已加入 PATH。从源码构建时也可以在仓库根目录运行 `.\bin\velalab.exe`。

[创建表盘](#快速开始) · [工程与构建](#工程和构建) · [工具链](#工具链) · [模拟器与设备](#模拟器与设备) · [Interconnect](#调试-interconnect) · [Canopus](#canopus) · [脚本与 JSON](#脚本调用) · [排查故障](#回执与故障)

直接运行 `velalab` 显示版本、命令分组和表盘开发示例，正常退出并返回 `0`。首页与 `velalab --help` 相同。`<…>` 表示必填项，`[…]` 表示可选项，输入命令时请用实际值替换占位符，省略括号。

| 要查看的内容 | 命令 |
|---|---|
| 工程类型与创建示例 | `velalab init --help` |
| 构建参数与输出位置 | `velalab build --help` |
| 如何创建调试实例 | `velalab emulator --help` |
| 安装和切换表盘的步骤 | `velalab help device watchface` |
| 设备日志的分类和持续读取选项 | `velalab help device logs` |
| 仅显示版本 | `velalab --version` |
| 检查是否有新版本 | `velalab check-update`（别名 `velalab update`） |

查询多级帮助时，`velalab help device logs` 无需指定实例。已写好命令时，也可以在末尾加 `-h` 或 `--help`，例如 `velalab device lab9 logs --help`。查看帮助不会启动设备。

## 快速开始

在已有工程目录执行 `velalab inspect`，或在准备好的空目录中初始化。以下示例以小米手环 9 Pro 为目标。

```sh
velalab init watchface --target xmb9p --id 921736407
velalab build
velalab inspect dist/main.face
velalab emulator create n67@3.1.190 lab9 --debug-service enabled --setup zh_CN
velalab device lab9 start
velalab device lab9 screenshot screen.png
```

这条创建命令会启用 Guest Tools，首次启动时自动确认虚拟配对并设置中文。手动配对可省略 `--setup zh_CN`，然后按[首次连接](BUILD.md#首次连接)操作。再次使用时直接开机，跳过 `create`。

```sh
velalab device lab9 status
velalab device lab9 watchface install dist/main.face
velalab device lab9 set-time "2026-12-31 23:58:00"
velalab device lab9 wake
velalab device lab9 screenshot preview.png
velalab device lab9 stop
```

固件通常会自动选中新表盘。安装回显为“已是当前表盘”时无需再次切换。若显示“当前未选中”，可在停机前执行 `velalab device lab9 watchface set 921736407`。若显示“当前选择未知”，可查看截图或用 `velalab device lab9 watchface list` 核对。

## 脚本调用

默认输出便于直接阅读。`--json` 只改变输出格式，返回相同的记录和信息，退出码保持一致。支持 `--details` 的命令可单独展开详情，也可用 `--details --json` 让脚本读取详情。

加 `--json` 后，单次操作向标准输出写一个 JSON 值，进度与错误使用标准错误。检查进程退出码，工具链未就绪、批量安装部分失败时仍可读到结构化报告。`--follow` 或 `--watch` 配合 `--json` 时，每批一行完整 JSON，首批可能为空。

```powershell
velalab toolchain check quickapp --json
velalab emulator list --json
velalab device lab10 status --json
velalab device lab10 status --details --json
velalab device lab10 quickapp list --json
velalab device lab10 interconnect messages org.example.demo --follow --json
```

| 范围 | 支持 `--json` 的命令 |
|---|---|
| 工程和工具链 | `init`、`inspect`、`build`、`targets`、`unpack`、`watchface`、`lvgl`、`toolchain`、`config`、`check-update` |
| 模拟器 | `emulator` 各子命令，以及 `official catalog/discover/parts/list/create` |
| 设备控制 | `start`、`stop`、`restart`、`status`、`pause`、`resume`、`wake`、`set-time`、`enable-app-events` |
| 观察和存储 | `commands`、`logs`、`widget-tree`、`screenshot`、`files`、`offline` |
| 设置和外设 | `settings`、`hardware` 及 `display/haptic/optical` 查询、`audio status/feed/export` |
| 通信与资源 | `interconnect`、`companion`、`quickapp`、`watchface`、`canopus` 各子命令，包括 `quickapp data` 的导入导出和 `canopus dev` |

有结构化结果时，脚本可以从回执取值。`quickapp launch` 的 `queued` 表示启动请求已入队，`quickapp restart` 成功后返回核对过的 `pid`。`interconnect send` 返回入队编号 `id`，应用回复从 `messages` 读取。消息和伴侣事件续读都用 `--cursor 会话:序号`，分别取 `cursor.after` 和 `cursor.sequence`。

`tap`、`swipe`、`button`、`crown`、`screen-off`、`keep-awake`、硬件输入和音频捕获开关等简单操作检查退出码即可。`shell`、`gdb` 和 `official start/console` 保留终端或脚本原始输出。

`emulator presets --details` 补充各固件的下载地址，仅支持本地导入的机型不提供下载地址。`emulator cache` 默认只列出本地文件，`--details` 同时列出未缓存的版本；仅支持本地导入的固件不进入缓存清单。三类 `install` 命令默认返回各实例的安装结果和失败数，`--details` 同时提供包信息和完整回执。`canopus status --details` 可查看协议参数和模块槽位，`toolchain check canopus --details` 可查看 SDK 目标和编译工具。

`emulator list --json` 返回实际实例目录 `directory`、可读取的 `instances` 和逐实例错误 `issues`。`pid` 非空表示实例运行中。受限环境可能重定向用户数据目录，确认连接同一数据目录时可显式指定 `VELALAB_HOME` 为 `instances` 的父目录。列表和状态查询只需读取实例目录。实时查询还需要连接本机模拟器管理进程，调试服务通信和快应用操作的互斥由管理进程负责。

原厂固件实例的 `start` 和 `restart` 由 `velalab-emulator` 创建运行目录、日志和运行记录。CLI 只需读取实例并启动管理进程。若子进程继承了沙箱的写入限制，命令会直接报告写入权限不足、失败步骤和路径。`stop` 只读打开现有锁文件，正常停止需要本机 QMP 连接，`--force` 需要结束对应宿主进程的权限。创建、删除、重置和修改实例配置仍需写入权限。

`device <实例> status --json` 的 `status.worker_error` 表示无法获得管理进程应答。实时调试还需要本机回环连接权限。`issues.resources` 单独报告进程统计读取问题，不代表设备已退出。只要已取得部分结果，就应检查 `issues` 和具体观察项中的错误字段。

## 运行控制与离线维护

```sh
velalab device band10 pause
velalab device band10 resume
velalab device band10 commands
velalab device band10 canopus dev resolve
velalab emulator cache
```

`commands` 向当前 NSH 查询命令和内置应用。关机后可以独占打开存档。以下示例先克隆，再查看副本的用户数据。

```sh
velalab emulator clone band10 copy10 --display-name "调试副本"
velalab device copy10 offline list data /
```

`velalab emulator reset copy10 --confirm` 会清除副本存档。原厂全量包不在原位置时用 `--ota 路径` 指定同版本文件。`velalab emulator cache --remove 型号@版本` 只清理已核验的受管下载包。分区命名与整卷操作见[关机存储](OFFLINE.md)。

日常调试不建议使用官方模拟器。通用 SDK 镜像只支持快应用，系统接口和外设行为可能与目标机型不同。需要官方环境时，可用 `velalab official catalog` 查看开发镜像，通过 `velalab official create lab50 vela-watch-5.0@20261106` 自动匹配运行时。屏幕参数与 `velalab official console` 的用法见[官方模拟器](OFFICIAL.md)。原厂固件的设备列表和启动命令始终只操作原厂实例。

## 工程和构建

| 命令 | 用途 |
|---|---|
| `init quickapp` | 创建快应用。可用 `--id` 指定包名，用 `--tool-version` 或 `--tool-path` 指定 Toolkit |
| `init watchface` | 生成带动态时钟和息屏的 [`main.vwf`](WATCHFACE-SOURCE.md) 与封面。表盘 ID 写入源码，`velalab.json` 记录工程类型和默认目标 `xmb10` |
| `init canopus` | 从已安装的 SDK 初始化模块。`--template` 可选 `c`、`rust`、`c-ui`、`rust-ui`，默认 `c` |
| `inspect [路径]` | 列出指定工程根目录的入口，也可直接检查 RPK、表盘或 Canopus 包。用 `--target` 核对 Canopus 固件目标 |
| `targets [watchface或canopus]` | 省略类型时从当前工程推断。指定类型时列出全部目标，加 `--project 路径` 可按工程筛选 |
| `build [路径]` | 构建指定工程。默认写入 `dist/`，快应用自定义命令沿用自己的产物路径。可用 `-o 目录` 或 `--output 目录` 指定产物目录 |
| `unpack 文件 [-o 目录]` | 解包表盘的图片、脚本和清单。默认新建同名无扩展名目录 |
| `watchface sources [--target 目标]` | 列出数据源别名、FPRJ 编号、XML 名称和 Lua 订阅键 |
| `watchface workouts [--target 目标]` | 列出可从表盘直接打开的运动项目和编号 |
| `watchface glyphs 字体 -o 新目录` | 将字符渲染为等尺寸、统一基线的 PNG 帧 |
| `lvgl encode / decode / transcode / inspect` | 编码、解码、转码和检查 LVGL 图片 |

`build`、`inspect`、`targets`、`unpack`、`watchface` 和 `lvgl` 支持 `--json`。`inspect --details` 显示工程根目录，或展开安装包信息。快应用可查看 Toolkit 和证书标记，Canopus 可查看各目标的 `artifacts`，表盘可查看页面、控件、图片和脚本。表盘详细检查和解包都可直接读取分发 ZIP。独立的 [表盘编译器](../compilers/watchface/README.md) 默认输出 JSON，`--pretty` 只控制缩进。`lvgl` 批量转换默认报告输出目录和数量，`--details` 列出各文件的编码信息。

初始化只在当前目录写入模板，不创建外层目录，不覆盖同名文件。新工程在根目录的 `velalab.json` 声明 `type`，可选 `quickapp`、`watchface` 或 `canopus`。可直接用工程目录、`velalab.json` 或具体入口构建。已有官方工程无需补配置，打开时不会改写文件。构建、安装、启动彼此独立。

- `inspect`、`build`、`targets` 和工具链命令只识别指定工程根目录的入口，包括约定路径 `src/manifest.json` 和 `resources/manifest.xml`。不会搜索子工程或向上查找父工程配置。工程在子目录时直接传入该目录或入口文件。
- 同目录的每个 `.vwf` 都是独立作品，有多个入口时请指定文件，例如 `velalab build Blue.vwf`，默认输出 `dist/Blue.face`。目录中多份 FPRJ 若组成[同一表盘的多个样式](../compilers/watchface/AUTHORING.md#样式配色和息屏)，可用目录构建，用文件指定首样式。`AOD` 目录中的息屏页不单列为候选。
- 检测不会执行 JS。构建时独占该工程，多个进程争用时会报错，检查仍可单独执行。
- 快应用默认构建调试版，加 `--release` 使用发布配置。表盘和 Canopus 直接构建发布版。
- 表盘默认使用内置 Rust 编译器。四种入口为 [VWF（`.vwf`）](WATCHFACE-SOURCE.md)、`.fprj`、Vela `manifest.xml` 和 GMF `wfDef.json`。VWF 从根元素读取 `id`，导入工程可在 `velalab.json` 中设置 `id`。默认目标读取 `velalab.json` 的 `target`。`--id` 和 `--target` 可临时覆盖。ID 为 1 至 12 位十进制字符串，保留前导零。只有 `.fprj` 能按 DeviceType 省略目标，涉及同类型设备的能力差异时仍需指定。
- 使用内置表盘编译器时，输出不能覆盖声明的输入文件，也不能放进会被递归打包的目录，例如 FPRJ 使用的 `app/`、`AOD/app/` 或 VWF 用 `<files src="lua/"/>` 引入的目录。只引用单个脚本时，仍可在同目录生成不同名的产物。
- `targets watchface` 列出目标、设备、画布和屏幕形状。加 `--details` 查看封面尺寸、原生分支与候选项上限、条件与天气同页、文字旋转、Lua 入口和 Lua 独立页。Lua 入口允许表盘运行脚本，Lua 独立页表示固件能从原生热区打开另一个脚本页。`targets --project 路径` 按主屏 `media`、工程设备或画布声明筛选。构建时再核对控件和素材。资源目标与模拟器预设的对应关系见[设备清单](DEVICES.md)，功能差异见[表盘编译目标](../compilers/watchface/PROFILES.md)。
- 默认使用内置 Rust 编译器。Windows 上可为 `.fprj` 显式选择 [EasyFace](#easyface)，构建时加 `--compiler easyface`。临时工程保留同目录的其他样式和 AOD 目录，交由 EasyFace 识别。复制时跳过旧产物、独立子工程和 adb，清除子进程 PATH 后按 `Compiler.exe -b 工程文件 输出目录 输出文件名 ID` 调用。对已知头部布局使用用户给出的 1 到 10 位十进制 ID 并读回验证。工程引用的素材应位于入口目录内。

### 表盘素材与 LVGL 图片

```sh
velalab watchface sources --target xmb10
velalab watchface workouts --target xmb11 --json
velalab watchface glyphs digits.ttf --size 48 --chars 0123456789 --color FFD061FF -o images/clock
velalab lvgl encode icon.png --target xmb10 -o icon.bin
velalab lvgl encode frames -f i8 --container v8-rle -o encoded
velalab lvgl inspect icon.bin
velalab lvgl decode icon.bin -o preview.png
velalab lvgl transcode encoded/000.rle -o expanded.bin
velalab inspect dist/main.face --details
```

`sources` 和 `workouts` 省略目标时列出全集。`glyphs` 接受 TTF 或 OTF，默认字号 40 像素，默认字符为 `0123456789-`，默认白色。结果包含字符顺序、尺寸、基线和位图列表。

`lvgl encode` 接受 PNG、JPEG、BMP 或目录。可用 `--target` 选择目标的原生透明格式，也可手动指定 `--format`、`--container` 和 `--helper-palette`。默认使用 i8 和 v8。容器可选 `v8`、`v8-rle`、`v9`、`v9-rle`、`v9-lz4`，RLE 输出用 `.rle`，其余用 `.bin`。批量转换保留相对目录结构。

### 快应用工程

第一次开发可以跟着[专注钟示例](QUICKAPP.md)构建、安装和调试应用。需要页面跳转和本地存储时看[两页计数器](../skills/velalab-quickapp/references/tally.md)。另见 [UX 组件语法](../skills/velalab-quickapp/references/ux.md)、[多屏布局](../skills/velalab-quickapp/references/screens.md)和[系统接口](../skills/velalab-quickapp/references/apis.md)。

快应用默认显示 Toolkit 提供的警告与源码位置，`--verbose` 将编译过程输出到标准错误。构建耗时写入标准错误。`--json` 的标准输出只含构建产物数组，每项给出类型、目标和路径。固件运行日志与编译诊断分开查看。

内置的 Toolkit 适配器在工程根目录内创建独立的 `.velalab-build-*` 临时目录，构建结束后清理该目录。它不会使用或删除工程旁同名的 `.temp_<工程名>`。构建会跳过已有 RPK，以及带 `velalab.json` 的子工程和由 `manifest.json`、`app.ux` 共同标识的嵌套应用。快应用构建取消或超时时，宿主会结束本次构建的子进程，避免旧命令继续写入产物。

在准备好的空目录执行以下命令。首次安装共享工具需要 Node.js 和 npm，日常构建只需要 Node.js 和已安装的 Toolkit。

```sh
velalab toolchain install quickapp
velalab init quickapp --id com.example.clock
velalab build
velalab build --release --output ../packages
```

最后一条命令需要准备发布签名。官方默认在 `sign/release/` 下查找 `private.pem` 和 `certificate.pem`，也支持直接放在 `sign/` 下。

新工程只生成 `src/`、`.gitignore` 和内容为 `{"type":"quickapp"}` 的 `velalab.json`。应用包名、版本、设备类型、页面入口仍写在 `src/manifest.json`。需要 npm 依赖时可自行添加 `package.json` 并安装。添加依赖、脚本或本地 Toolkit 都不会改变默认构建方式。

- 默认用 Node.js 调用官方 `VelaUxBuilder`。所选清单决定源码目录，`--release` 决定编译模式。调试和发布均默认生成 JSC 字节码，减少设备加载页面时解析 JS 源码的内存开销。需要保留 JS 源码时，在工程根目录的 `quickapp.config.js` 中设置 `module.exports = { enableJsc: false }`。
- VelaLab 将 Toolkit 的中间文件和打包目录放在临时目录中，忽略 `quickapp.config.js` 的 `outputPath` 和 `releasePath`。构建成功后只将本次 RPK 写入 `dist/` 或 `--output` 指定的目录，仅替换同名包。
- 同一工程有多个入口时可用 `velalab build extra/manifest.json` 选定入口。工程根目录的 `velalab.json` 或 `quickapp.config.js` 可让非标准入口共用工程设置。单独的上级 `package.json` 不会接管产物目录。构建会核对 RPK 根清单的包名和 `versionCode`。要完整检查包内容，请使用 `velalab inspect 文件.rpk`。

如果原工程需要 npm 脚本或其他构建程序，在 `velalab.json` 中按模式显式指定。下面展示两种写法。

```json
{
  "type": "quickapp",
  "build": {
    "debug": "npm run build",
    "release": {
      "command": "npm run release",
      "artifact": "out/clock.rpk"
    }
  }
}
```

命令在工程根目录执行，Windows 使用 `cmd.exe`，Linux 使用 `/bin/sh`。多入口脚本可以从环境变量 `VELALAB_ENTRY` 读取所选 `manifest.json` 的绝对路径。字符串写法要求 `dist/` 顶层有唯一新增或更新的 RPK，忽略 `*.diff.rpk`。内容或修改时间变化都算更新，可识别保留时间戳的缓存恢复，也允许重新生成内容相同的包。自定义位置或多个产物时用 `artifact` 指定文件。未配置的模式仍使用官方构建器。已配置命令的模式不能同时传入 `--tool-path` 或 `--tool-version`。自定义命令自行管理工具和依赖，执行失败或没有新包时直接报错。

## 工具链

```sh
velalab toolchain list
velalab toolchain check
velalab toolchain install quickapp@2.0.5
velalab toolchain check canopus --language rust
velalab toolchain install canopus --language c
velalab toolchain update quickapp
velalab toolchain remove quickapp@2.0.5
```

- `check`、`install`、`update` 省略类型时使用当前工程，也可用 `--project` 指定工程。尚未创建工程时直接指定类型，例如 `velalab toolchain check quickapp`。类型后加 `@版本` 选择具体版本。内置表盘编译器随 VelaLab 更新。
- 共享 AIoT Toolkit 和 Canopus SDK 按版本独立存放。更新保留其他版本，移除只处理对应的受管版本。Canopus 的更新和移除不清理公用宿主编译器。存放位置见[程序与数据目录](BUILD.md#程序与数据目录)。
- 快应用首次默认安装 Toolkit 2.0.5 和 JSC 1.0.8。没有指定版本时使用已安装的最高受管版本。受管 JSC 只在启用时加载。外部 Toolkit 按自己的规则加载 JSC。显式检查会加载构建适配器依赖的接口、核对工程依赖范围和 JSC 可执行文件，不执行工程配置脚本。Toolkit 及受管 JSC 按所选工具链确定版本，不按工程的 npm 版本约束选择。脚本动态启用且未声明的依赖由实际构建判断。VelaLab 不修改外部工具或向工程写入依赖。
- 在 `velalab.json` 用 `"toolkit": "2.0.5"` 固定版本，或用 `"toolkitPath": "node_modules/aiot-toolkit"` 选择外部包。Canopus 使用 `sdk`、`sdkPath` 和 `target`。配置文件中的路径相对于工程根目录。命令行显式指定的版本或路径会取代工程的工具选择。
- 检查快应用时，`toolchain check` 会实际加载构建器，并检查工程声明的依赖。成功后会区分内置、受管和外部工具，列出版本及所选路径。通过 `CANOPUS_ROOT` 选择的 SDK 属于外部工具。`toolchain update canopus` 始终更新并检查受管 SDK，保留外部 SDK 和原有构建选择。如果调试和发布都使用自定义命令，且未另选工具，检查会说明依赖由命令管理，不执行脚本。安装共享工具和常规构建都不要求先装齐所有开发依赖。

### EasyFace

在 Windows 上，先解压自己取得的 EasyFace 工具包。`--from` 指向直接包含 `Compiler.exe` 的目录。导入会复制编译器和配套文件，跳过可能触发自动上传的 `adb.exe`，原目录保持不变。

```powershell
velalab toolchain install easyface --from "D:\EasyFace"
velalab toolchain list
velalab toolchain check easyface
velalab build examples/watchface/pulse/Pulse.fprj --compiler easyface --id 0012345678
```

- 版本取自 `Compiler.exe` 的文件版本。多个版本可共存，默认按数值选择最高版本。`check` 检查所选文件和版本，不执行编译。
- 用 `velalab toolchain check easyface@4.23.0.0` 检查指定版本。构建时用 `--compiler easyface --tool-version 4.23.0.0` 固定版本，缺失时直接报错。
- 新版本用 `install easyface --from` 导入，不联网更新，也不覆盖已有版本。用 `velalab toolchain remove easyface@4.23.0.0` 删除受管副本。仅安装一个版本时可省略 `@版本`。
- 临时使用外部编译器可运行 `velalab toolchain check easyface --tool-path "D:\EasyFace\Compiler.exe"`，构建时加 `--compiler easyface --tool-path "D:\EasyFace\Compiler.exe"`。外部编译器同目录存在 `adb.exe` 时会拒绝运行，可改用上面的导入方式。

## 模拟器与设备

| 命令 | 用途 |
|---|---|
| `emulator presets [板型]` | 列出主要设备、默认固件和支持 Canopus 模块开发的固件。传 `o66` 或 `xmb10` 查看全部可选固件、[屏幕参数](DEVICES.md#屏幕形状与遮罩)和同系列各板型的支持情况。`--details` 展开全部板型和下载地址，已指定板型时只列它的下载地址；仅支持本地导入的机型不提供下载地址。JSON 的 `canopus.default_supported` 表示默认固件是否支持，`canopus.versions` 列出所有支持的版本 |
| `emulator list` | 列出实例标识、显示名称、设备、固件与运行状态 |
| `emulator create 预设 标识` | 从原厂全量 OTA 创建独立实例，不预装快应用。可指定 `n67@3.1.190`，或用 `xmb9p` 选标准版。可加 `--ota 文件` 使用本地原厂全量固件；小米手环 12（`r66`、`r66nfc`、`r66tc`）必须提供 `--ota 文件` |
| `emulator config 标识` | 查看名称、调试服务与开发初始化设置。关机时可修改 |
| `emulator delete 标识` | 删除已停止的实例及其存档 |

`emulator create` 将固件来源、下载进度、镜像生成、初始化和保存阶段写到标准错误流。下载时在终端原地刷新，重定向后定期输出一行。百分比和预计剩余时间只针对已知总大小的固件下载。标准输出保留创建结果。

查预设、创建实例和指定缓存板型时，既可用代号，也可用 [AstroBox 资源 ID](DEVICES.md#astrobox-资源-id)。共用 ID 选择标准版。设备操作始终指定实例标识。标识用作目录名，长度为 1 到 48 个字符，首字符为英文字母或数字，其余还可用下划线和短横线。创建或配置时可用 `--display-name "小米手环 9"` 指定显示名称，未指定时沿用标识。改名不改变命令或存档位置。更多创建选项见[构建说明](BUILD.md)。

创建或配置实例时，用 `--debug-service enabled` 启用[设备调试服务](GUEST_TOOLS.md)。可另加 `--setup zh_CN` 授权首次虚拟配对自动确认、跳过教程并同步语言。已有配对保留原语言。只传 `--setup` 不会启用服务。停用保留设置，重新启用时无需再传语言。用 `--clear-setup` 取消开发初始化授权，用 `--debug-service removed` 移除服务及其设置。

```sh
velalab emulator create n67@3.1.190 dev1 --display-name "小米手环 9 Pro" --debug-service enabled --setup zh_CN
velalab emulator config dev1
velalab emulator config dev1 --debug-service disabled
velalab emulator config dev1 --debug-service enabled
```

下面每行都加 `velalab device 标识` 前缀。

| 操作 | 说明 |
|---|---|
| `start`、`stop`、`restart` | 默认等待固件启动就绪，启动或重启可加 `--no-wait` 提前返回、加 `--debug` 在本次启动开放本机 GDB 和串口。停止或重启可加 `--force` 处理无响应实例 |
| `status` | 运行时显示屏幕、连接、校时、调试服务、宿主占用和故障摘要。停机后显示上次运行、退出原因和保存的配置。启动与退出时间按宿主本地时区显示 |
| `status --details` | 显示会话标识和退出详情。运行中另查复位代次、调试端口、CPU 寄存器、时制、运行时钟和内存池 |
| `status --tasks`、`status --storage /data`、`status --challenge 123` | 额外查看任务和栈、指定路径的文件系统空间或调试服务的整数回显。可组合使用 |
| `logs [-n 数量]` | 查看串口、模拟器和蓝牙输出，标注当前或已结束的会话。每类默认 40 行 |
| `logs --source 分类 [-n 数量] [--errors] [--follow]` | 固件日志，可选 `quickapp`、`navigation`、`system`。取最近 1 至 500 条，默认 40 条。可筛选异常或持续读取 |
| `files ls [路径]`、`files stat 路径`、`files mkdir 路径`、`files mv 路径 新路径`、`files rm 路径` | 管理运行中设备的目录和文件。移动不覆盖已有条目，删除目录要求为空 |
| `files get 设备路径 本地文件`、`files put 本地文件 设备路径 [--replace]` | 下载到新文件，上传显式指定替换才允许覆盖 |
| `shell [命令]`、`gdb` | 需要调试服务和本次以 `--debug` 启动。前者打开交互终端或执行一条命令，后者输出会话专用的 GDB 命令文件 |
| `shell --serial "uname -a"` | 通过本次调试启动的串口执行单条命令。无需调试服务，须有实时 NSH 提示符 |
| `widget-tree [--details] [--watch] [--at X Y]` | 查看交互状态和裁剪前的逻辑坐标。屏幕旋转后请对照截图换算触点。`--at` 只显示矩形覆盖坐标的节点，`--watch` 随整页变化更新。三个选项可单独使用 |
| `hardware`、`hardware 子命令` | 停机时显示可设置的输入、单位和范围。运行时另显示挂载的外设、当前读数与采样数，可用子命令设置输入。`× 3` 表示三轴分别适用该范围。GNSS 只显示有无信号。详见[传感器](SENSORS.md) |
| `screenshot [文件]`、`widget-tree` | 保存实时 PNG 或查看当前控件层次。省略文件时写入当前工作目录的 `screenshot.png`。`--raw` 保留完整矩形画布 |
| `screen-off` | 调用固件灭屏，息屏表盘由固件和设备设置决定 |
| `keep-awake on`、`keep-awake off` | 启用调试服务时每次开机默认常亮。关闭后恢复系统超时。切换常亮不会代替唤醒或修改系统设置 |
| `wake` | 通过设备调试服务调用固件亮屏接口，确认屏幕已进入可交互状态。已亮屏时跳过。息屏表盘也可以唤醒。不会模拟按键或触摸 |
| `tap X Y`、`swipe X Y X2 Y2` | 点按或滑动。可加 `--duration 毫秒` 指定时长，或加 `--raw` 放开屏幕轮廓限制 |
| `button 按键`、`crown 步数` | 按实体键或旋转表冠。按键可加 `--duration 毫秒`，表冠可用负数 |
| `settings list`、`settings get 键`、`settings set 键 值` | 查看[固件系统设置](#设备设置和时制)的取值范围、读数和保存结果 |
| `hardware display`、`hardware haptic`、`hardware optical` | 查看[面板、马达和光学传感器](#外设和音频)状态 |
| `audio status`、`feed`、`clear`、`capture`、`export` | [麦克风输入和播放捕获](#外设和音频) |
| `set-time 时间 [--hour-cycle 12或24]` | 本地时间如 `09:30`、`"2026-12-31 23:58:00"` 或带偏移的 RFC 3339。仅给时分时使用电脑当天日期 |
| `interconnect peer 包名 状态` | 模拟该包在手机端的状态，可选 `connected`、`disconnected`、`uninstalled` |
| `interconnect send 包名 文本`、`interconnect send 包名 --file 文件` | 通过内置伴侣发送 UTF-8 文本或文件原始字节 |
| `interconnect messages [包名] [--cursor 会话:序号] [--follow]` | 查看本次运行的双向消息，加 `--follow` 持续接收 |
| `companion builtin`、`disconnect`、`astrobox` | 连接、断开内置伴侣，或交给本机 AstroBox。用 [伴侣命令](#模拟手机操作) 发通知、推送天气和读取设备上报 |
| `quickapp install 文件`、`watchface install 文件`、`canopus install 文件` | 安装对应资源。只有安装支持用逗号分隔多个实例，如 `velalab device lab9,lab10 quickapp install demo.rpk` |
| `quickapp install 文件 --if-changed`、`watchface install 文件 --if-changed` | 在线核对 RPK 或表盘运行文件，相同则跳过安装，安装后复核。MWZ 只发送和核对其中的主文件 |
| `quickapp list [包名]` | 按包名合并安装登记、程序文件、任务和最近页面。分列显示程序版本与登记版本 |
| `quickapp launch 包名 [--page 页面]`、`quickapp remove 包名` | 启动请求成功表示已入队。手环 9 `n66@3.1.32` 上指定页面仍可能打开首页，跳转结果以设备显示为准。卸载会读回安装列表 |
| `quickapp stop 包名` | 可能先唤醒屏幕，通过调试服务确认前台后发送返回手势，无需连接手机 |
| `quickapp restart 包名 [--page 页面]` | 先通过内置伴侣核对安装，再经调试服务正常退出、唤醒并重新启动，返回新任务号 |
| `enable-app-events` | 在需要的固件上显式请求系统 INFO 日志。需授权开发初始化，每次开机只生效一次。详见 [Guest Tools](GUEST_TOOLS.md) |
| `quickapp data 包名` | 查看实际程序和数据位置。应用退出后可追加 `export 文件` 导出备份、`import 文件` 导入同包名的 ZIP，或 `clear` 清理数据 |
| `canopus status` | 查看安装资源、注册表、收件箱、运行节点、固件目标、框架状态、模块版本和激活错误码 |
| `watchface list`、`watchface set ID`、`watchface remove ID` | 查询、切换和卸载表盘 |
| `canopus enable ID`、`canopus disable ID`、`canopus activate ID` | 启用、禁用和激活模块 |
| `canopus switch-generation ID`、`canopus cancel-pending ID`、`canopus remove ID` | 切换到另一代、取消待生效的切换或移除模块 |

查询资源时不会主动连接、配对或唤醒设备。安装、启动应用或手动校时也不会重连。需要切回内置伴侣时使用 `velalab device <实例标识> companion builtin`。未连接内置伴侣时，快应用列表仍显示调试服务能读到的部分，缺失证据显示为未知。指定包名时即使缺少登记和程序清单，也会显示查到的同名任务。任务列显示是否在运行，前台、后台和页面事件只表示最近记录。停止或重启中途失败时，会列出已完成的操作。

每次开机后，模拟器在后台连接并自动校时一次。普通启动返回后，首次使用仍可能等待屏幕上的配对确认。此时可以截图、点按和查询状态。启用 Guest Tools 时，默认启动会核对原生应答。若授权开发初始化，还会等校时请求入队，读取固件保存的语言和时区。`--no-wait` 可提前返回。`start --timeout 120` 和 `restart --timeout 120` 将本次等待上限设为 120 秒。超时会结束这次等待，后台继续启动、连接和校时。可用 `status` 或 `logs` 查看进度。手动设时会等开机校时结束，所有时间按宿主机时区显示。后续重连不再校时。模拟器退出时释放连接，保留配对。

开机和手动校时使用宿主时区。省略 `--hour-cycle` 时，沿用 Guest Tools 读到的[设备时制](SYSTEM_SETTINGS.md#12-和-24-小时制)。未启用服务或属性尚未建立时省略该字段。`status` 显示最近入队的校时请求，手动校时会保留本次开机的自动校时错误。设备没有提供校时完成回执，核对实际显示请查看表盘。CLI 正常输出文本或表格，失败向标准错误输出原因并返回非零。多台安装按设备报告结果，任一失败则整体返回非零。

### 设备设置和时制

`emulator config` 管理存档选项。`device … settings list` 按实例固件列出支持的键、读写权限和范围，关机时也可用。`get` 和 `set` 需要启用 Guest Tools 并以 `--debug` 启动。

```sh
velalab device lab9 settings list
velalab device lab9 settings get screen-timeout
velalab device lab9 settings set screen-timeout 20s
velalab device lab9 settings set auto-brightness off
velalab device lab9 settings set brightness 180
velalab device lab9 settings set quiet-hours 22:00-07:00
velalab device lab9 set-time 09:30 --hour-cycle 24
velalab device lab9 status --details
```

开关用 `on`、`off`，档位和亮度用整数。`screen-timeout`、`return-home` 可用 `20s`、`20000ms` 或毫秒整数，支持自动息屏时可用 `automatic`。时段按设备本地时间，可跨日。`--details` 通过 Guest Tools 读取已发布的 12/24 小时时制。

`get` 和 `set` 显示设置名和读数，时长带 `s` 或 `ms`。运行值与已发布的属性一致时合并显示，不一致或单项读取失败时分别列出。两项都读取失败时 `get` 以非零状态退出。

`set` 写入一次，等待运行值和属性值都匹配。支持主动提交的固件会提交设置库中**全部待写项**。输出区分已确认保存、已请求但未确认、由固件自行保存。后两种情况立即停机可能丢失变更。发布或提交失败时报告错误，保留最后一次读数，不再补写。详见[系统设置实测](SYSTEM_SETTINGS.md)。

### 外设和音频

`hardware` 列出当前外设。`display` 返回面板可见性、原始亮度码和控制器统计。`haptic` 返回振动状态、波形、持续时间和拒绝原因。`optical` 返回光学通道、水位和溢出。以下命令按机型能力选用。

```sh
velalab device lab9 hardware display
velalab device lab9 hardware haptic
velalab device lab9 hardware optical
velalab device lab9 hardware optical signal 25 12000 12200 12400 12200
velalab device lab9 hardware optical clear
velalab device watch audio status
velalab device watch audio feed voice.wav
velalab device watch audio feed voice.pcm --rate 16000 --channels 1 --bits 16
velalab device watch audio clear
velalab device watch audio capture internal-dac on
# 在设备上播放后关闭捕获，导出保留的窗口
velalab device watch audio capture internal-dac off
velalab device watch audio export internal-dac playback.wav
```

`optical signal 频率 样本…` 循环输入 24 位 ADC 计数，频率单位 Hz。`optical enqueue 转换字…` 提交按当前时隙和接收器标记的 32 位十进制整数。两种输入互斥，`clear` 只停止循环，保留队列。

`audio feed` 将完整文件提交给麦克风队列，设备决定何时消费。`clear` 清空尚未消费的输入。`.wav` 使用 16、24 或 32 位整数 PCM，自动读取格式。其他扩展名使用交错的小端原始 PCM，16 位占 2 字节，24 和 32 位占 4 字节，不重采样。输出端口有 `internal-dac` 和可选的 `speaker-i2s`，独立开启捕获。每次 `capture 端口 on` 会替换该端口原有的捕获记录，`off` 停止捕获并保留数据。`export` 保存当前窗口到新文件，按扩展名选择格式，不覆盖同名文件。

### 模拟手机操作

```sh
velalab device lab9 companion request battery
velalab device lab9 companion events --follow
velalab device lab9 companion notify --title "测试" --text "你好"
velalab device lab9 companion withdraw velalab 1
velalab device lab9 companion configure app-layout grid
velalab device lab9 companion configure sync-dnd on
velalab device lab9 companion configure phone-dnd off
velalab device lab9 companion configure notifications --auto-screen on --only-lockscreen off --only-wear on
velalab device lab9 companion weather add shanghai 上海
velalab device lab9 companion weather send weather.json
velalab device lab9 companion weather set-config celsius --alerts on
```

- `builtin`、`disconnect`、`astrobox` 分别连接、断开内置伴侣或交给外部。普通命令不会主动连接。`notify` 支持 `--source`、`--id`、`--app-name`、`--subtitle`、`--time`。默认来源和编号为 `velalab`、`1`，默认使用当前宿主时间，撤回时指定相同来源和编号。
- `request --help` 列出电量、佩戴、存储和应用排列等查询。发送后只报告入队和连接代次。`events [--cursor 会话:序号] [--follow]` 读取上报，`--follow` 持续观察至 Ctrl+C。上报按类型显示，保留时间、事件游标、连接代次、服务和命令号。上报可能交错到达，注意连接代次和历史缺口。
- `request app-order` 后，从最新的“应用顺序”事件行复制游标，按表格下标执行 `reorder-apps 会话:序号 下标…`。下标从 0 开始，必须提供完整排列，用后重新查询。
- `weather locations`、`weather config` 请求地点和温标。`weather remove 地点编号 名称` 删除地点。`weather send` 的 JSON 文件内容为 [MCP 天气示例](EMULATOR-MCP.md#手机侧操作)中的 `weather` 对象。详见[虚拟伴侣联调](COMPANION_DEBUG.md)。

### 截图与触控范围

截图按[机型屏幕轮廓](DEVICES.md#屏幕形状与遮罩)裁剪，外侧像素完全透明。图片保留设备的原始宽高和坐标，左上角为 `(0, 0)`。点按和长按检查触点，直线滑动仅在按下前检查起点和终点。任一端点越界，整次滑动都不会发送。

例如手环 10 的屏幕为 212×520，最上方一行仅能点击 x 为 94 至 117 的位置。调试屏幕边缘时可在单次命令中加 `--raw`。

```powershell
velalab device band10 screenshot visible.png
velalab device band10 screenshot full.png --raw
velalab device band10 tap 0 0 --raw
velalab device band10 swipe 0 0 106 260 --raw
```

设备离线时截图会直接报错。`--raw` 允许在矩形画布内操作，坐标仍须满足 `0 ≤ x < 宽度`、`0 ≤ y < 高度`。

### 调试 Interconnect

想先跑通双向收发，可以用[传个信和 Python 手机端](../examples/quickapp/README.md#传个信)。

先启动实现了 `@system.interconnect` 的快应用。下面用[气压示例](../emulator/examples/xring_relay_app)的消息格式发送一次请求，再读取应用回传的同一张票据和采样值。

```powershell
velalab device lab9 interconnect send org.velalab.relay '{"kind":"read","ticket":"1234abcd"}'
velalab device lab9 interconnect messages org.velalab.relay --follow
```

发送返回本地入队序号。应用收到消息后是否回复由应用决定。实例在内存里保留最近 128 条双向记录，关闭 CLI 后仍可读。把输出的 `--cursor 会话:序号` 原样传回即可续读。位置按筛选前的全部消息推进，筛选结果为空时仍会显示。如果记录已丢失，会注明缺失的序号范围。序号按本次运行递增。重启后旧游标会报错，省略 `--cursor` 可从新会话的保留记录开始读。非 UTF-8 内容显示为 Base64。

内置伴侣在连接期间一直监听，默认向设备报告手机端 `connected`。用 `interconnect peer org.velalab.relay disconnected` 模拟断开，或用 `uninstalled` 模拟手机端未安装。这两种状态下该包无法从宿主发送消息，设备上的应用和其他包保持不变。设回 `connected` 或重新建立内置连接即可恢复。消息发送复用本次连接的应用信息，设备端自行变更安装后可用 `quickapp list` 刷新。

要和 AstroBox 插件联调，执行 `velalab device lab9 companion astrobox`。需要安装支持 Mirage Connect 的 AstroBox 并注册 `astrobox://`。在 AstroBox 中确认连接结果。此时 VelaLab 暂停安装、校时等内置蓝牙操作，也不会记录外部消息。画面、输入、日志和 Guest Tools 仍可用。在 AstroBox 中断开后，执行 `velalab device lab9 companion builtin` 恢复内置连接。

### 从快应用日志定位错误

```powershell
velalab device lab9 logs --source quickapp -n 80
velalab device lab9 logs --source navigation -n 40
velalab device lab9 logs --source system -n 20
```

`quickapp` 包含应用输出、生命周期、JS 引擎错误及固件记录的堆栈。手环 9 Pro 与手环 10 上 `console.log` 和 `console.info` 都记为 INFO。行号来自设备执行的代码。不同应用共用固件日志，时间按固件原文显示，校时前后可能跳变。

有可用的调试服务时读取实时日志，其余情况读取实例镜像中的存档。命令标明实际路径和来源，遇到截断或断档会提示。加 `--follow` 可持续读取实时日志。固件落盘有延迟，文件可能包含上一次开机记录。日志轮换后不会拼接历史压缩包。查不到日志文件时会报出具体路径。排查早期开机故障时省略 `--source` 查看串口和宿主输出。

### 调试固件

普通启动不开调试端口。需要 NSH 时在已关机的实例上连续执行下面两行，已开机则显式使用 `restart`。手环 9 Pro 的 NSH 只在启动早期响应。

```powershell
velalab device lab9 start --debug --no-wait
velalab device lab9 shell --serial "uname -a"
```

`start` 和 `status --details` 会列出本次启动的两个本机地址。用支持 ARM 的 GDB 执行输出中的 `target remote 127.0.0.1:端口`、`info registers pc`、`detach`。调试器暂停 CPU 期间设备服务也会暂停。串口同时保存到本次运行日志，可用 TCP 终端直接连接。NSH 的命令输出可能与启动消息交错。未出现提示符时不发送命令。下次普通开机恢复为纯日志串口。

详见[开发实例操作与常见失败](GUEST_TOOLS.md)。在线操作要求该固件具备相应能力。

## Canopus

工程入口为 `Canopus.toml`，同目录的 `Canopus.<变体>.toml` 可按文件选择。直接指定该工程目录时优先使用主清单。从工作区根目录可运行以下示例。

```sh
app=examples/canopus/hydration
target=xiaomi-band-11-4.100.179
velalab toolchain check --project "$app"
velalab targets canopus --project "$app"
velalab build "$app" --target "$target" -o out
velalab inspect "out/lab_water-1.0.0-$target.canopus" --target "$target"
```

构建库固定为 Canopus 0.2.1。宿主直接调用 Rust 库、Clang 和 LLD。Rust 模块还使用 Cargo、rustc、llvm-ar 和 `thumbv8m.main-none-eabi`。Windows x64 和 Linux 共用构建逻辑。检查或构建不会安装主机工具。Cargo 按工程配置解析依赖并执行构建脚本，构建前请确认信任工程及其依赖。离线环境应提前准备依赖缓存。

- Canopus SDK 的选择顺序为 `--tool-path`、环境变量 `CANOPUS_ROOT`、VelaLab 受管版本。前两项应指向含 `sdk/c` 与 `targets` 的 SDK 根目录，路径无效时直接报错。工具路径优先显式 `CC`、`LD`、`AR`、`CARGO`、`RUSTC`，再查受管工具和 PATH。
- 默认受管 SDK 为 `0.2.1+cc4eb43`。检查或安装指定版本时使用 `canopus@0.2.1+e311190`，初始化、目标查询或构建时使用 `--tool-version 0.2.1+e311190`。也可通过 `--tool-path` 指定相同的本地 SDK。
- 只有一个可选固件时可直接构建。有多项时应从 `targets` 选择完整的固件目标。部署到指定实例前，先核对 `device 标识 canopus status` 报告的目标。逗号分隔多个完整目标可构建多目标包，安装时只选择与设备完全一致的一项。
- `inspect` 无需 SDK。它读取原生 TAR，包括上游的多目标包，检查 CMI2、哈希、ARM ELF、模块描述符、有效资源和翻译。指定目标时仅对选中的 ELF 和生效资源附加详细解析。CLI 显示模块 ID、可用的版本信息和固件目标。设备更新以 CMI2 里的整数版本码为准。
- 四个编号含义不同。`target_pack_revision` 对应 SDK 目标包，`module_abi` 为其目标接口，`canopus_abi` 为公共模块 ABI，`framework_revision` 来自正在运行的 Supervisor。安装前先匹配完整 `target_id`。设备未向 CQD1 提供固件哈希，CMI2 中的固件哈希由设备在暂存时核对。
- Rust 的 `CanopusInfo.locale_or_scan_summary` 原样保留 CQD1 偏移 32 的数值。b12b70d 的 Supervisor 在此写扫描摘要，e311190 与 cc4eb43 写语言编号，无法仅凭相同的框架修订号认定其含义。

Windows 准备、Aeris、资源、启动管理器及设备复验见 [Canopus 开发指南](CANOPUS.md)。

## 回执与故障

CLI 区分内容相同已跳过、已确认、已接收但还未确认、需要重启和失败。下表列出模拟器 MCP 的结构化字段，便于自动化核对实际设备状态。

| 可见结果 | 如何判断 |
|---|---|
| `device_quickapp` 执行 `launch` 的 `queued=true` 或 `device_set_time` 的 `time_sent` | 请求已入队。用截图或控件树核对实际效果 |
| 错误对象有 `error`，没有 `accepted` | 没有可用的成功回执。可能是输入或配对问题、传输中断、对端拒绝或不支持。超时后需先查询设备 |
| `accepted=false, confirmed=false` | 已收到明确的 CPC2 失败或拒绝回执，见 `result` 及设备诊断 |
| `error=readback_failed, accepted=true, confirmed=false` | 已收到接受回执，后续读回失败。先查看 `reason` 和设备状态 |
| `status=skipped` | 文件相同，未发送安装请求 |
| `status=accepted` | 请求已接受，可能仍在排队，或读到旧版本、待生效状态、缺失版本等 |
| `status=confirmed` | 读到了本次操作对应的目标状态。启用配置与实际运行分别确认 |
| `reboot_required=true` | Supervisor 明确要求重启。可与已确认的启用或禁用配置同时出现。模拟器不会代为重启 |
| `reboot_required=null` | 没有足够信息判断重启需求。`Completed` 回执对应 `false` |

CLI 的批量安装先绑定各实例当前的运行会话，再检查资源类型与文件并保留同一份字节，再逐个安装到指定实例。重复实例和无效产物在发送前拒绝，单台失败不阻止后续设备。每台设备的安装和读回均在同一管理请求及蓝牙会话锁内执行。快应用安装后要读到唯一匹配包名和版本的应用。同名多条会报错，旧版本或未列出返回 `status=accepted`，同时显示目标版本和实际读回的情况。

表盘安装必须读回指定 ID，有版本时也必须匹配。设备省略版本时仍返回真实条目，无法确认更新已替换旧版本。`Session::install_resource` 的表盘记录和 `Session::watchfaces` 使用同一个 `Watchface` 类型，`version_code` 来自设备。若未报告唯一的当前表盘，列表的 `current` 为 `null`。切换必须读回选中，卸载必须读回目标已消失。安装回显中的选择状态取自设备读回的 `current`，与安装确认状态分开显示。模拟器不追加切换命令。

Canopus 通过 CPC2 分块传输。安装前须取得 Supervisor 的完整 `target_id` 并在包内精确匹配。查询失败、目标缺失或不匹配时停止，不从机型推断。若 Supervisor 报告 `safe_mode=true`，在传输任何原生包数据前拒绝安装。其他管理操作仍由 Supervisor 分别裁决。模块请求返回 `Rejected`、`Disallowed`、`Failed` 时，CLI 报错，模拟器 MCP 的 `structuredContent` 保留 `accepted=false`、`confirmed=false` 和小写 `result`。`supervisor` 为可选的 CQD1 快照，其 `error_code` 是 Supervisor 最近错误码。`Failed` 时还尝试查询 `observed`，其中 `activation_error` 为模块自己的有符号错误码。诊断中断不抹掉原回执，纯通信超时不推断设备拒绝。原生安装保留 AstroBox 的分块校验、逐块确认与失败清理。安装和管理命令的最终请求都保留原始回执。`result` 为 `accepted`、`queued` 或 `running` 时不依据旧记录确认成功，`reboot_required=null`。只有 `completed` 和 `reboot_required` 进入成功确认。正常回执的 `observed` 是实际模块记录，尚未回读或已移除时为 `null`。

- 安装核对 `target_id`、模块 ID、`requested_version` 和安装状态。明确要求重启或有待切换标志时，旧代记录不能确认新包。版本码相同的内容变更无法通过列表识别，发布更新应递增版本码。
- `switch-generation` 请求下次加载另一代模块。`has_alternate` 仅表示另一代存在，可能是已取消的新版本。取消切换不会删除该版本。模拟器先在同一连接锁下查询待切换标志。已排期时再次请求切换会报错。要取消待生效的更新或切换，CLI 使用 `canopus cancel-pending ID`，模拟器 MCP 调用 `device_canopus` 并指定 `action="cancel_pending"`。排期后须重启并复查版本。取消要求版本未变且待切换标志清零。
- 启用只认已启用、就绪、活跃或启动常驻状态，禁用只认已禁用。单独的“已安装”状态不能区分启动意图，`enabled` 保留 `null`。禁用待重启与待移除不能作为最终状态。
- 激活须读到活跃或启动常驻、无激活错误、无待切换标志，并且该次激活没有被延迟到重启后。移除需要在完整列表中确认目标消失。模拟器不为安装或启用附加激活请求。

如果管理进程已经收到成功回执，但随后查询中断，模拟器 MCP 的 `structuredContent` 会保留回执。例如以下为一次启用请求的字段示例，省略了错误消息中的具体路径和原因。

```json
{"instance":"dev1","id":"ui_demo","accepted":true,"confirmed":false,"reboot_required":true,"error":"readback_failed","message":"启用模块 ui_demo 后读回查询中断"}
```

Rust 客户端可从 `anyhow::Error` 用 `downcast_ref::<velalab_emulator::install::ReadbackFailure>()` 读取 ID、重启要求和原因。若管理连接中断导致调用端收不到回执，结果只报告错误。请先查询列表再决定是否重试。

## 接入模拟器 MCP

将客户端的命令设为 `velalab-mcp`，或填 `bin/velalab-mcp` 的绝对路径，Windows 上加 `.exe`。默认使用 stdio。附加参数 `--http 17867` 可在 `http://127.0.0.1:17867/mcp` 提供本地 Streamable HTTP。完整工具和参数见 [模拟器 MCP 工具目录](EMULATOR-MCP.md)。

在终端运行 `velalab build /work/app` 构建快应用。将输出的 RPK 路径传给 `device_quickapp` 的 `install` 操作。指定一个已启动并配对的实例。以下是 `tools/call` 的 `params`。

```json
{"name":"device_quickapp","arguments":{"instance":"dev1","action":"install","path":"/work/app/dist/org.vela.keytrial.debug.1.0.rpk"}}
```

从 `structuredContent` 读取回执。安装表盘或模块时分别用 `device_watchface` 或 `device_canopus` 的 `install` 操作。

需要直接嵌入应用时，请参考 [Rust 库调用示例](RUST.md#从工程到产物)。
