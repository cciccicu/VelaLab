# QEMU 硬件实现

硬件实现已合入公开 Fork，对应 [BEST1700 早期传感器 ROM](https://github.com/cciccicu/qemu-miwear/commit/aa3b444) 和 [BES 板型与接线](https://github.com/cciccicu/qemu-miwear/commit/ca4debe70dd412390f30f546b7fee9d4d98ea786)。Windows、Linux 和 macOS 默认使用[固定提交](source.sh)，无需单独应用补丁。

## 调试增强

早期 Linux 联调使用的补丁 `0001` 到 `0066` 对应原始调试补丁，基于 `1220882`。这批实现已经并入 [QEMU Fork](https://github.com/cciccicu/qemu-miwear/compare/122088289c37e1ddf3923f4473fcadd053b1c3e0...e4a57c776e3ef609550ff341fc7d6186a07af611)。查看具体改动时可从下列提交开始。

- 传感器和定位见 [惯性传感器](https://github.com/cciccicu/qemu-miwear/commit/1cd783e3d3dba3465a7b6d8fa86204b0ffa39ef1)、[光学传感器](https://github.com/cciccicu/qemu-miwear/commit/4fd0e5c14eb69f9062292aa9f8897b171f6d4e9b)和 [AG3335 定位](https://github.com/cciccicu/qemu-miwear/commit/009ef72a8c330b03fe2fe6949fdb018dd6982764)。
- 音频和供电见 [PCM 输入输出](https://github.com/cciccicu/qemu-miwear/commit/f03f5e4dbd94a0858ab33c32667cd02a79cc9fa1)、[扬声器](https://github.com/cciccicu/qemu-miwear/commit/06530d78b7af3e40f111245e6912dc37fafcaec2)和[充电状态](https://github.com/cciccicu/qemu-miwear/commit/4e99f12fc7d22ceaf65d5244a7bb158e78e43b09)。
- 交互见 [BES 屏幕状态](https://github.com/cciccicu/qemu-miwear/commit/eef0f71db8055f1020ec0b22894d1fb7557f5387)、[光学表冠](https://github.com/cciccicu/qemu-miwear/commit/9c9b914aafb6660cb97ec9b022f095d0758bacb4)和[振动反馈](https://github.com/cciccicu/qemu-miwear/commit/773d0dcb795ca373fd4764aae85e1cdca6d53c6e)。
