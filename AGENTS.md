# 参与 VelaLab 开发

先读 [README](README.md) 了解用户怎样使用 VelaLab，再按[源码目录](CONTRIBUTING.md#从哪里读代码)找到要改的模块。

## 在哪里改

- 只有一个客户端有问题时，先查该客户端。多个客户端在同一步出错时，检查它们调用的 Rust 接口。修改[公开接口](docs/DESIGN.md#公开接口)时，同步更新调用方、示例和文档。
- 模拟器的启动、观测和停止应能在无图形界面的环境下完成。设备无响应时，宿主仍要能读取诊断信息并停止实例。不要用静默重试或自动重启掩盖故障。
- 芯片和外设模型在独立的 QEMU 仓库维护。修改 AstroBox 模块时，把补丁放在 [third_party/astrobox](third_party/astrobox/)，按[上游依赖说明](third_party/README.md)登记应用顺序。

## 怎样验证

首次使用 Cargo 前，按[贡献指南](CONTRIBUTING.md#从源码开始)准备依赖。优先检查本次修改的包。例如修改表盘编译器后，运行 `cargo check --locked -p velalab-watchface`，再用能覆盖这次改动的[示例](examples/watchface/)或[回归用例](compilers/watchface/fixtures/)验证。

验证机型兼容性时，选择[目标设备的原厂固件](docs/DEVICES.md)。小米官方模拟器使用通用 SDK 镜像，它的测试结果只能说明该镜像上的行为。

提交时写清测试环境、操作和实际结果。涉及设备时，注明机型、固件版本和最后到达的界面。区分上游记录、源码分析、模拟器实测和实体设备实测。
