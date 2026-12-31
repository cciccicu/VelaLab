# 导入、产物和验证

## 区分四种源码

| 入口 | 识别与改法 |
|---|---|
| `.vwf` | 根为小写 `watchface`，每文件一个独立作品，字符串 ID 放根元素，画布来自资源目标 |
| `.fprj` | EasyFace XML。保留 `FaceProject`、`DeviceType`、`Screen`、`Widget`、`Shape`、位图序列和相对目录。默认内置 Rust 编译器。只有此类可以利用 DeviceType 省略目标，同尺寸不同能力时显式传目标 |
| `manifest.xml` | Vela 表盘。`Watchface` 中 `Resources` 声明资源，`Theme` 中 `Layout ref="@名称"` 引用。`DataItemText` 的格式串和 `Content source` 配套。指定 `--target`，核对上级 `description.xml` 的产品、尺寸、版本 |
| `wfDef.json` | GMF。核对 `previewImg`、`elementsNormal`、`elementsAod` 与 `images/`、`images_aod/`，有 `faces` 时按各样式目录。指定目标和实际安装 ID |

FPRJ 用 `Bitmap` 指封面。`AOD/` 是配套息屏，脚本资源通常位于 `app/`，不要塞进新的 VWF 路径约定。同目录有相同作品信息的 FPRJ 可能合并成多样式。内置编译器的 `v:themes="none"` 可关闭自动合并，`v:` 扩展需声明 `xmlns:v="urn:velalab:watchface"`。交给官方编译器时保持原格式，不依赖扩展。

同一个小时源，VWF 用 `{hour:D2}`，FPRJ 的 `Value_Src` 查 `@hour` 或原始编号，Vela XML 用 `<Content source="timeHour"/>`。用 `velalab watchface sources --target xmb10` 核实，别从一种格式把语法原样复制到另一种。

```sh
velalab build Dial.fprj --target xmb10 --id 0000921
velalab build resources/manifest.xml --target xmb11 --id 0000922
velalab build wfDef.json --target xmb10 --id 0000923
```

Windows 需要原版 EasyFace 时由用户提供含 `Compiler.exe` 的目录。先 `velalab toolchain install easyface --from "D:/EasyFace"`，再 `velalab build Dial.fprj --compiler easyface --id 0000921`。EasyFace 通道使用 1–10 位 ID。导入工程还可用 `velalab.json` 的 `id` 和 `target` 固定值。查看进一步格式时查仓库 `compilers/watchface/AUTHORING.md` 对应章节。

用 `velalab targets --project main.vwf --details` 核对目标的封面尺寸 `preview_sizes`、Lua 入口 `lua_entry` 和独立页 `lua_shortcuts`。将 `main.vwf` 换成实际入口。

## 确认作品确实在运行

原厂固件需已配对的实例。下面的 `lab10` 假定为手环 10。将示例中的实例标识和文件路径换成实际标识与本次构建输出的绝对路径。MCP 每行是一次调用的参数。

```jsonl
{"name":"device_watchface","arguments":{"instance":"lab10","action":"install","path":"C:/work/dist/xmb10/Dawn.face"}}
{"name":"device_watchface","arguments":{"instance":"lab10","action":"list"}}
{"name":"device_status","arguments":{"instance":"lab10"}}
{"name":"device_screenshot","arguments":{"instance":"lab10"}}
```

1. 检查 `watchface.current`。为真时已选中，为假且需要展示时再用 `device_watchface` 的 `{"instance":"lab10","action":"select","id":"831600701"}`。为 null 时先查列表和画面。CLI 对应 `velalab device lab10 watchface set 831600701`，动词不同。
2. `status:"accepted"` 或读不到版本时，报告未确认的部分。注意相同 ID 的旧包。按设备支持，`.mwz` 安装会选择其中的运行文件。
3. 动态时间看跨秒或跨分的两帧。需要专门验证跨日才用 `device_set_time` 改时钟。文字控件可查树，图集、指针和图形需要看截图。官方工具字节与内置产物相同不作为验收条件。
4. 在设备设置里确认 AOD 已开启。调试常亮时，可以用 `velalab device lab10 screen-off` 手动灭屏。要测试自动熄屏，先用 `velalab device lab10 keep-awake off` 恢复系统超时。`screen_state` 为 `always_on` 时，截图检查息屏画面，并观察时间能否正常跨分钟更新。`off` 表示屏幕已关闭。最后唤醒设备，检查亮屏表盘是否恢复。

## 找错的顺序

- 源码报错先看具体入口、XML 转义、大小写、ID、字段类型、样式优先级和有效的 `media`。
- 封面异常查 `preview_sizes` 与 `bitmap` 的边界。页面不更新查数据源、数据是否实际可用、是否误画进静态 SVG。轨迹过大查预绘采样和变化面积。
- 安装失败先查资源目标和实际固件。Lua 入口、独立页、条件与编辑共存是分别验证的能力。报告实际目标、固件、观察到的页面和仍未验证的部分。
