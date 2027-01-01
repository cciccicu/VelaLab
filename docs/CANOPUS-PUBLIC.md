# Canopus 公开版 Manager 的固件支持

使用 Linux x86_64 上的 VelaLab、原厂固件 QEMU 和[公开 Manager 2.1.1](https://github.com/Searchstars/Canopus-Manager-AstroBox-Release/blob/b954cd0a169214af6dc80c9face59f656e07c22f/manifest_v2.json)，表盘 ID 为 `000000000000`，版本码 131329。下表记录保留原厂属性位置的 Guest Tools 启动卷。只验证安装与管理服务，不在公开版上传本地模块。需要构建部署模块时，参阅[开源开发版的用法](CANOPUS-DEVELOPMENT.md)。

## 核对步骤

为每个板型和版本单独创建实例。核对原厂 AP 对应的精确目标和表盘资源。除注明的对照外，均启用开发初始化和 Guest Tools。开机配对后使用[开发模块](../crates/canopus-development/src/lib.rs)分别执行以下操作。

1. 用 `check-services` 单独读取应用、表盘列表和 Guest Tools Info。用 `install-community` 通过配对服务安装公开原包，保留原始安装结果。再次确认列表和服务。
2. 用 `check-manager community` 单独核对已安装的 `resource.bin`，确认 ID、版本、当前状态和 SHA-256。缺少回执时不自动补发，另行记录观察结果。
3. 用 `resume community` 核对表盘文件并点击一次“安装 Canopus”，观察页面及 CPC2 目标。再次核对应用、表盘和 Guest Tools。独立运行 `probe`，检查设备节点、Supervisor 和模块查询结果。

## Manager 2.1.1

| 板型 | 固件 | 服务响应 |
| --- | --- | --- |
| n67 | 3.1.190 | CPC2 确认 |
| o66 | 3.1.28 | CPC2 确认 |
| o66nfc | 3.1.28 | CPC2 确认 |
| o66 | 3.1.33 | CPC2 确认 |
| o66nfc | 3.1.33 | CPC2 确认 |
| p67 | 3.101.036 | CPC2 确认 |
| p67 | 3.101.043 | CPC2 确认 |
| q66 | 4.100.139 | 有界面，CPC2 超时 |
| q66nfc | 4.100.139 | 有界面，CPC2 超时 |
| q66 | 4.100.155 | CPC2 确认 |
| q66nfc | 4.100.155 | CPC2 确认 |
| q66 | 4.100.179 | CPC2 确认 |
| q66nfc | 4.100.179 | CPC2 确认 |
| q66 | 4.100.188 | CPC2 确认 |
| q66nfc | 4.100.188 | CPC2 确认 |
| q66 | 4.100.211 | CPC2 确认 |
| q66nfc | 4.100.211 | CPC2 确认 |
| q66 | 4.100.230 | CPC2 确认 |
| q66nfc | 4.100.230 | CPC2 确认 |

“CPC2 确认”表示运行与独立查询均收到符合本机原厂 AP 的完整 `target_id`。

## 手环 11 4.100.139 的版本对照

普通版和 NFC 版都能显示安装完成，但 2.1.1 的 CPC2 查询超时。需要确认模块能否工作时，请以 `probe` 读到的 Supervisor 目标和模块状态为准。开发自己的模块请看[开发版的固件支持](CANOPUS-DEVELOPMENT.md#开发版与公开版的固件支持)。
