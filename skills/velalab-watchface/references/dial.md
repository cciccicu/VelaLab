# 单文件例子 · 晨线

把下列内容保存为 `Dawn.vwf`。一份源码含独立封面、实时钟、秒数、可点击电量弧和息屏。封面是固定构图，实时区的原生文字由固件刷新。新作品用自己的 ID。

## Dawn.vwf

```xml
<watchface id="831600701" name="Dawn" version="65537" lang-zh-cn="晨线">
  <screen preview="#cover">
    <bitmap id="cover" style="width:100%;height:100%">
      <rect style="width:100%;height:100%;background-color:#080E19"/>
      <vector class="sun">
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 40">
          <path d="M8 36 A32 32 0 0 1 72 36 Z" fill="#FFBA62"/>
          <path d="M0 38H80" stroke="#FFE2AB" stroke-width="2"/>
        </svg>
      </vector>
    </bitmap>
    <image src="#cover"/>
    <text class="time">{hour24:D2}:{minute:D2}</text>
    <text id="seconds">{second:D2}</text>
    <arc value="{battery}" action="settings"
         style="left:50%;top:73%;translate:-50% -50%;width:66px;height:66px;
                radius:29px;stroke-width:4px;color:#FFBA62;background-color:#3B352B"/>
  </screen>
  <aod>
    <text class="time" id="night">{hour24:D2}:{minute:D2}</text>
  </aod>
  <style>
    text { text-align:center; color:#FFF3D6; }
    .sun { width:80px; height:40px; left:50%; top:27%; translate:-50% -50%; }
    .time { height:60px; top:44%; translate:0 -50%; font-size:46px; }
    #seconds { top:56%; height:32px; font-size:24px; translate:0 -50%; color:#FFBA62; }
    #night { top:50%; color:#61615D; }
    @media (min-width:300px) {
      .time { height:76px; font-size:60px; }
    }
  </style>
</watchface>
```

在当前目录运行以下命令，分开输出，避免第二个目标覆盖第一个。

```sh
velalab build Dawn.vwf --target xmb10 -o dist/xmb10
velalab build Dawn.vwf --target xmb9p -o dist/xmb9p
velalab inspect dist/xmb10/Dawn.face --details
```

要改成自己的数字字体，在现有 `style` 内声明 `@font-face { font-family: Dial; src: url("fonts/Dial.ttf"); }`，给 `.time` 加 `font-family: Dial;`。准备有授权的本地字体，确认 0–9 与冒号字形齐全、时钟宽度能容纳五个字符。需要封面也显示时间时，另用本地字体在 `bitmap` 中排静态样例文字，或用手绘路径。不要把动态时间移进封面。
