# 来源与许可

依赖版本以工作区 `Cargo.lock` 为准。各 Cargo 包的源代码、完整许可和第三方声明随 crates.io 对应版本提供。可用 `cargo tree --locked -p velalab-watchface` 核对解析结果。未捆绑字体、参考工具、第三方表盘或素材。

## 编译器与图像库依赖

| 包及版本 | 用途 | SPDX 许可 |
|---|---|---|
| [anyhow 1.0.105](https://crates.io/crates/anyhow/1.0.105) | 原接口的错误链 | MIT OR Apache-2.0 |
| [serde 1.0.230](https://crates.io/crates/serde/1.0.230) | 原接口及检查清单 | MIT OR Apache-2.0 |
| [ab_glyph 0.2.33](https://crates.io/crates/ab_glyph/0.2.33) | 本地字体轮廓和栅格化 | Apache-2.0 |
| [clap 4.6.10](https://crates.io/crates/clap/4.6.10) | 命令和参数 | MIT OR Apache-2.0 |
| velalab-images | 与 Canopus 共用的 PNG、JPEG、BMP、LVGL 和 RLE 编解码 | 随本工程 |
| [data-url 0.3.2](https://crates.io/crates/data-url/0.3.2) | 与 usvg 使用相同的 data URL 解析规则，定位无效的内嵌图片 | MIT OR Apache-2.0 |
| [encoding_rs 0.8.44](https://crates.io/crates/encoding_rs/0.8.44) | XML 严格解码 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| [gif 0.14.2](https://crates.io/crates/gif/0.14.2) | GIF 解码和帧控制信息 | MIT OR Apache-2.0 |
| [image 0.25.10](https://crates.io/crates/image/0.25.10) | JPEG、BMP 解码及测试图片写入 | MIT OR Apache-2.0 |
| [indexmap 2.15.0](https://crates.io/crates/indexmap/2.15.0) | 保持资源与样式的插入顺序 | Apache-2.0 OR MIT |
| [kurbo 0.13.2](https://crates.io/crates/kurbo/0.13.2) | 曲线细分和弧长 | Apache-2.0 OR MIT |
| [lz4_flex 1.0.0](https://crates.io/crates/lz4_flex/1.0.0) | LVGL 9 图片的 LZ4 块编解码 | MIT |
| [png 0.18.1](https://crates.io/crates/png/0.18.1) | PNG 读写、索引和透明度 | MIT OR Apache-2.0 |
| [roxmltree 0.21.3](https://crates.io/crates/roxmltree/0.21.3) | XML 元素、命名空间和位置 | MIT OR Apache-2.0 |
| [resvg 0.51.0](https://crates.io/crates/resvg/0.51.0) | 通过 usvg、tiny-skia 解析完整 SVG 并栅格化。关闭默认功能，启用 text、raster-images。传入工程字体和经校验的位图 | Apache-2.0 OR MIT |
| [serde_json 1.0.157](https://crates.io/crates/serde_json/1.0.157) | CLI JSON、测试清单 | MIT OR Apache-2.0 |
| [simplecss 0.2.2](https://crates.io/crates/simplecss/0.2.2) | SVG 局部样式表与绘制引用检查 | Apache-2.0 OR MIT |
| [svgtypes 0.16.2](https://crates.io/crates/svgtypes/0.16.2) | SVG 长度、路径和图形引用解析 | Apache-2.0 OR MIT |
| [tempfile 3.27.0](https://crates.io/crates/tempfile/3.27.0) | 同目录暂存，成功后发布 | MIT OR Apache-2.0 |
| [zeno 0.3.3](https://crates.io/crates/zeno/0.3.3) | 路径描边与覆盖率 | Apache-2.0 OR MIT |
| [zip 0.6.6](https://crates.io/crates/zip/0.6.6) | 只读 ZIP，stored / deflate | MIT |

## 算法与数据格式

- `src/lvgl/quantize.rs` 与 `octree.rs` 对照 [Pillow 12.0.0 的 libImaging](https://github.com/python-pillow/Pillow/tree/12.0.0/src/libImaging) 中的 `Quant.c`、`QuantHeap.c` 和 `QuantOctree.c`，实现加权中位切分、堆的并列顺序及可选的两级 RGBA 色表。下附 Pillow 与相应作者声明。
- LVGL 格式号、调色板、通道顺序与转换规则对照任务给定的 `LVGLImage.py` 和 `LVGLImage_v8.py`。两者 SHA-256 分别为 `1a5c8b9f82dea0efa7f86069ffdc04ce9297da1332b2c9809291def89f099454` 和 `ca8931d8139c1cf4b0bfa1d6255b02f59a4555d8cfbb0f805ade69a7e119d038`。下附配套的 LICENSE.LVGL。JSLab 源码与素材的许可见输入资料的 JSLab-LICENSE，本项目只在选择运行外部对照测试时读取它们。
- 工程字段参考 [Mi-Create project.py](https://github.com/ooflet/Mi-Create/blob/d7aa9e682d43a2454363dbaaba809125901f7b06/src/utils/project.py)。多主题表参考 [Band 10 格式研究](https://github.com/utsabfdahal/band10-toolkit/blob/015545f7cacfe8904812da438b950933e3937b9a/docs/research.md)。分发层参考工作区 AstroBox-NG 的 `core/src/device/xiaomi/resutils.rs` 测试、[glyco-band 的封装布局](https://github.com/Neruaka/glyco-band/blob/2d6158a93655f11749490cd92ff31bdf924f4dbc/watchface/tools/make-mwz.sh) 和 [AstroBox 发布 ID 格式](https://github.com/AstralSightStudios/AstroBoxCreatorConsole/blob/9cc20768faad4b78d2819ad96706a5704db4e6c7/app/logic/publish/watchface-id.ts)。这些材料用于辨认字段，未复制其程序或测试包。

## PIL / Pillow

```text
Quant.c and QuantHeap.c
Written by Toby J Sargeant.
Copyright (c) 1998 by Toby J Sargeant
Copyright (c) 1998-2004 by Secret Labs AB. All rights reserved.

The Python Imaging Library (PIL) is

    Copyright © 1997-2011 by Secret Labs AB
    Copyright © 1995-2011 by Fredrik Lundh and contributors

Pillow is the friendly PIL fork. It is

    Copyright © 2010 by Jeffrey 'Alex' Clark and contributors

Like PIL, Pillow is licensed under the open source MIT-CMU License:

By obtaining, using, and/or copying this software and/or its associated
documentation, you agree that you have read, understood, and will comply
with the following terms and conditions:

Permission to use, copy, modify and distribute this software and its
documentation for any purpose and without fee is hereby granted,
provided that the above copyright notice appears in all copies, and that
both that copyright notice and this permission notice appear in supporting
documentation, and that the name of Secret Labs AB or the author not be
used in advertising or publicity pertaining to distribution of the software
without specific, written prior permission.

SECRET LABS AB AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS
SOFTWARE, INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS.
IN NO EVENT SHALL SECRET LABS AB OR THE AUTHOR BE LIABLE FOR ANY SPECIAL,
INDIRECT OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM
LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE
OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
PERFORMANCE OF THIS SOFTWARE.
```

## QuantOctree

```text
Copyright (c) 2010 Oliver Tonnhofer <olt@bogosoft.com>, Omniscale

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## LVGL

```text
MIT licence
Copyright (c) 2025 LVGL Kft

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the “Software”), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED “AS IS”, WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## 工具和公开资料

以下来源仅用于核对文件结构、控件语义或离线差异。没有将其表盘、脚本、工具、设备数据库或图像编入产品。

- [m0tral/EasyFace](https://github.com/m0tral/EasyFace/tree/b3255e12246181a6287329221f3bed51411d9ba8) 设备表、说明和 [MiWatchLuaWatchfaces](https://github.com/m0tral/MiWatchLuaWatchfaces) 的实际工程用于核对原始编号、控件及脚本。
- [Band 10 Pro 格式记录](https://github.com/zhiquanchi/miband10pro-face/blob/9ce824f9ce5ee2828881ef86b299a186cead641f/native/FORMAT.md) 和 [Band 11 编译工具](https://github.com/AIR-pixel/miband11-watchface-maker/blob/fc896c36d516c9853d061399891f686208716551/watchface-tool/watchface_tool/facebin.py) 用于对比索引色和脚本资源表。
- [VelaWatchFaceEditor](https://github.com/YULIANGMAX/VelaWatchFaceEditor/tree/d85509b0bd3daab4bd294e1ada809deef434e4f5) 公开的 XML 字段和示例用于检查 manifest.xml，GMF 输入字段参照 [Wisp-9Pro](https://github.com/SSTWRTG/Wisp-9Pro)、[xiaomi-watch-s3-diy](https://github.com/thecoolboyhan/xiaomi-watch-s3-diy) 和 [band11-lab](https://github.com/xaiojie/band11-lab) 的工程。示例 Drift 的独立矢量文件使用 [Rive](https://github.com/rive-app/rive-runtime) 格式。
- 多样式 Lua 的动作编号与负载共享规则对照 [vela-band-facekit/packer.py](https://github.com/aadct/vela-band-facekit/blob/5525ce47ef4204e7e549bcd991f346dd4a8f501c/facekit/packer.py)，保留其 [MIT 声明](https://github.com/aadct/vela-band-facekit/blob/5525ce47ef4204e7e549bcd991f346dd4a8f501c/LICENSE)。

```text
MIT License

Copyright (c) 2026 aadct

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
