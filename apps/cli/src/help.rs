//! Chinese presentation for the CLI. Command spelling and parsing belong to clap.
use clap::{
    Arg, Command,
    error::{ContextKind, ErrorKind},
};
use std::{error::Error, process::ExitCode};

pub(super) const HOME: &str = concat!(
    r#"    _    __     __      __          __
   | |  / /__  / /___ _/ /   ____ _/ /_
   | | / / _ \/ / __ `/ /   / __ `/ __ \     VelaLab  v"#,
    env!("CARGO_PKG_VERSION"),
    r#"
   | |/ /  __/ / /_/ / /___/ /_/ / /_/ /     穿戴设备开发工具链
   |___/\___/_/\__,_/_____/\__,_/_.___/

  用法    velalab <命令> [参数] [选项]       <必填>  [可选]

  工程与构建
    init <类型>           在当前目录创建快应用、表盘或 Canopus 模块工程
    inspect [路径]        查找工程入口，查看安装包信息
    targets [类型]        列出表盘或模块支持的编译目标
    build [工程]          构建当前目录或指定工程，显示产物路径
    unpack <表盘文件>     提取表盘中的图片、脚本和清单
    watchface <操作>      查询表盘数据源和运动跳转，生成字体图片
    lvgl <操作>           转换和检查 LVGL 图片

  环境与设备
    toolchain <操作>      检查、安装和更新编译工具
    config <操作>         查看或修改全局配置（如用户数据目录）
    check-update          检查是否有新版本（别名 update，仅只读提示）
    emulator <操作>       查看机型和固件，创建或管理模拟器实例
    official <操作>       官方模拟器（不建议使用），通用镜像与真机固件有差异
    device <实例> <操作>  控制设备、安装应用和表盘、读取日志

  快速开始 · 在空目录中为小米手环 10 开发表盘
    velalab init watchface --id 921736407                   创建表盘工程
    velalab build                                           编译表盘
    velalab emulator create o66 band10                      创建模拟器实例
    velalab device band10 start                             启动设备
    velalab device band10 watchface install dist/main.face  配对后安装
    velalab device band10 screenshot preview.png            保存预览截图

  帮助    velalab help <命令> 或 velalab <命令> --help    版本    velalab -V"#,
);

pub(super) const INIT: &str = "示例
  velalab init quickapp --id com.example.demo
  velalab init watchface --target xmb10
  velalab init canopus --template rust

请在不同的空目录中分别创建工程。已有工程可直接用 velalab inspect 查看。";

pub(super) const BUILD: &str = "示例
  velalab build
  velalab build ./demo --release
  velalab build main.vwf --target xmb10
  velalab build Dial.fprj --compiler easyface --id 921736407

目录内有多个入口时，先用 velalab inspect 查看，再指定入口文件。";

pub(super) const TARGETS: &str = "示例
  velalab targets watchface
  velalab targets canopus --project ./demo";

pub(super) const INSPECT: &str = "示例
  velalab inspect
  velalab inspect dist/main.face
  velalab inspect dist/main.face --details";

pub(super) const UNPACK: &str = "示例
  velalab unpack dist/main.face -o ./assets";

pub(super) const WATCHFACE_TOOLS: &str = "示例
  velalab watchface sources --target xmb10
  velalab watchface workouts --target xmb11 --json
  velalab watchface glyphs digits.ttf --size 48 -o images/clock

编译表盘用 velalab build，安装和切换用 velalab device <实例> watchface。";

pub(super) const LVGL: &str = "示例
  velalab lvgl encode icon.png --target xmb10 -o icon.bin
  velalab lvgl inspect icon.bin
  velalab lvgl decode icon.bin -o preview.png";

pub(super) const TOOLCHAIN: &str = "示例
  velalab toolchain check
  velalab toolchain install quickapp
  velalab toolchain install easyface --from D:\\EasyFace
  velalab toolchain check easyface
  velalab toolchain list";

pub(super) const EMULATOR: &str = "示例 · 创建小米手环 10 调试实例
  velalab emulator presets
  velalab emulator cache
  velalab emulator create o66 band10 --debug-service enabled --setup zh_CN
  velalab device band10 start --debug

创建时按需下载固件。已有实例可用 velalab emulator list 查看，无需重复创建。";

pub(super) const DEVICE: &str = "示例 · 查看设备状态与快应用日志
  velalab device band10 status
  velalab device band10 pause
  velalab device band10 resume
  velalab device band10 commands
  velalab device band10 screenshot screen.png
  velalab device band10 logs --source quickapp --follow

持续读取日志需启用设备调试服务。按 Ctrl+C 结束读取。";

pub(super) const QUICKAPP: &str = "示例 · 安装后按包名启动，再查看应用日志
  velalab device band10 quickapp install demo.rpk
  velalab device band10 quickapp launch com.example.demo
  velalab device band10 logs --source quickapp

请将文件名和包名换成实际值。用 velalab inspect demo.rpk 查看包名。";

pub(super) const WATCHFACE: &str = "示例 · 设备连接内置伴侣后安装表盘
  velalab device band10 watchface install dist/main.face
  velalab device band10 screenshot preview.png

固件通常会自动选中新表盘。安装结果会显示设备报告的选择状态。
若未选中，可用 watchface list 查看完整编号，再手动切换。编号须保留前导零。
  velalab device band10 watchface set 921736407";

pub(super) fn localize(command: Command) -> Command {
    command
        .subcommand_value_name("命令")
        .mut_args(value_name)
        .mut_subcommands(localize)
}

fn value_name(arg: Arg) -> Arg {
    let Some([name]) = arg.get_value_names() else {
        return arg;
    };
    let label = match name.as_str() {
        "INSTANCE" => "实例",
        "PRESET[@VERSION]" => "机型[@版本]",
        "OTA" => "固件文件",
        "DISPLAY_NAME" => "显示名称",
        "DEBUG_SERVICE" | "STATE" => "状态",
        "LOCALE" => "语言",
        "PROJECT" => "工程",
        "KIND" => "类型",
        "ID" => "标识",
        "TARGET" => "目标",
        "TEMPLATE" => "模板",
        "COMPILER" => "编译器",
        "TOOL" => "工具",
        "TOOL_PATH" | "PATH" => "路径",
        "VERSION" => "版本",
        "LANGUAGE" => "编程语言",
        "OUTPUT" => "输出路径",
        "FILE" => "文件",
        "INPUT" => "输入路径",
        "FONT" => "字体文件",
        "SIZE" => "字号",
        "CHARS" => "字符序列",
        "COLOR" => "颜色",
        "FORMAT" => "图片格式",
        "CONTAINER" => "版本与压缩方式",
        "DEVICE_PATH" => "设备路径",
        "LOCAL_FILE" => "本地文件",
        "DEST" => "目标路径",
        "ARCHIVE" => "备份文件",
        "COMMAND" => "命令",
        "TIMEOUT" => "秒数",
        "CHALLENGE" => "整数",
        "DURATION" => "毫秒数",
        "BUTTON" => "按键",
        "STEPS" => "步数",
        "TO_X" => "终点X",
        "TO_Y" => "终点Y",
        "TIME" => "时间",
        "HOUR_CYCLE" => "时制",
        "LINES" => "条数",
        "SOURCE" => "来源",
        "KEY" => "设置名",
        "VALUE" => "值",
        "PACKAGE" => "包名",
        "PAGE" => "页面",
        "TEXT" => "文本",
        "CURSOR" => "游标",
        "QUERY" => "查询项",
        "SNAPSHOT" => "事件游标",
        "INDICES" => "下标",
        "APP_NAME" => "应用名",
        "TITLE" => "标题",
        "SUBTITLE" => "副标题",
        "LAYOUT" => "布局",
        "AUTO_SCREEN" | "ONLY_LOCKSCREEN" | "ONLY_WEAR" | "ALERTS" => "开关",
        "LOCATION_KEY" => "地点编号",
        "NAME" => "名称",
        "UNIT" => "温标",
        "PORT" => "输出端口",
        "RATE" | "RATE_HZ" => "采样率",
        "CHANNELS" => "声道数",
        "BITS" => "位深",
        "SAMPLES" => "样本",
        "WORDS" => "转换字",
        "PERCENT" => "百分比",
        "CODE" => "原始码",
        "MV" => "电压",
        "LOAD_MA" => "负载电流",
        "PA" => "气压",
        "CENTI_C" => "温度",
        "CHANNEL0" => "通道0",
        "CHANNEL1" => "通道1",
        "LATITUDE_UDEG" => "纬度",
        "LONGITUDE_UDEG" => "经度",
        "ALTITUDE_DM" => "高度",
        "SPEED_CMS" => "速度",
        "COURSE_DECI_DEG" => "航向",
        _ => return arg,
    };
    arg.value_name(label)
}

// clap generates these captions after the command tree is built. Only apply
// them to help and usage text, never to arguments or device output.
fn captions(mut text: String) -> String {
    for (label, chinese) in [
        ("Usage: ", "用法  "),
        ("Commands:", "命令"),
        ("Arguments:", "参数"),
        ("Options:", "选项"),
        ("[OPTIONS]", "[选项]"),
        ("[COMMAND]", "[命令]"),
        (
            "Print this message or the help of the given subcommand(s)",
            "查看当前命令或子命令的帮助",
        ),
        ("Print help for the subcommand(s)", "查看指定子命令的帮助"),
        (
            "Print help (see more with '--help')",
            "查看简要帮助，完整说明请用 --help",
        ),
        (
            "Print help (see a summary with '-h')",
            "查看完整帮助，简要说明请用 -h",
        ),
        ("Print help", "查看帮助"),
        ("Print version", "查看版本"),
        ("[default: ", "[默认值 "),
        ("[possible values: ", "[可选值 "),
        ("Possible values:", "可选值"),
    ] {
        text = text.replace(label, chinese);
    }
    text
}

pub(super) fn display(error: clap::Error) -> ExitCode {
    match error.kind() {
        ErrorKind::DisplayHelp => print!("{}", captions(error.to_string())),
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            eprint!("{}", captions(error.to_string()))
        }
        ErrorKind::DisplayVersion => print!("{error}"),
        _ => report(&error),
    }
    ExitCode::from(error.exit_code() as u8)
}

fn report(error: &clap::Error) {
    use ContextKind as C;
    let get = |key| error.get(key).map(ToString::to_string).unwrap_or_default();
    let arg = get(C::InvalidArg);
    let value = get(C::InvalidValue);
    let reason = match error.kind() {
        ErrorKind::InvalidSubcommand => format!("未知命令“{}”", get(C::InvalidSubcommand)),
        ErrorKind::UnknownArgument => format!("无法识别参数“{arg}”"),
        ErrorKind::MissingSubcommand => "请指定子命令".into(),
        ErrorKind::MissingRequiredArgument => format!("缺少必要参数 {arg}"),
        ErrorKind::ArgumentConflict if arg == get(C::PriorArg) => format!("重复指定了 {arg}"),
        ErrorKind::ArgumentConflict => format!("{arg} 与 {} 不能同时使用", get(C::PriorArg)),
        ErrorKind::InvalidValue if value.is_empty() => format!("{arg} 需要提供一个值"),
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            let mut message = format!("{arg} 不接受“{value}”");
            if let Some(source) = error.source() {
                if source.is::<std::num::ParseIntError>() {
                    message.push_str("，请填写范围内的整数");
                } else if !source.to_string().is_ascii() {
                    message.push_str(&format!("，{source}"));
                }
            }
            message
        }
        ErrorKind::TooFewValues => format!("{arg} 至少需要 {} 个值", get(C::MinValues)),
        ErrorKind::WrongNumberOfValues => format!("{arg} 需要 {} 个值", get(C::ExpectedNumValues)),
        ErrorKind::TooManyValues => format!("{arg} 的值过多"),
        ErrorKind::InvalidUtf8 => "参数包含无效字符".into(),
        _ => "无法解析命令，请检查参数格式".into(),
    };
    eprintln!("错误　{reason}");
    let values = get(C::ValidValue);
    if !values.is_empty() {
        eprintln!("可选值  {values}");
    }
    for key in [C::SuggestedSubcommand, C::SuggestedArg, C::SuggestedValue] {
        if let Some(suggestion) = error.get(key) {
            eprintln!("相近写法  {suggestion}");
        }
    }
    if let Some(usage) = error.get(C::Usage) {
        eprintln!("\n{}", captions(usage.to_string()));
    }
    eprintln!("使用 --help 查看完整用法。");
}
