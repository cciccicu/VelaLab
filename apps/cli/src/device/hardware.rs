use super::Switch;
use anyhow::Result;
use clap::Subcommand;
use emulator::{
    Device, GnssFix, HardwareCapability, HardwareInput, InstanceError,
    hardware::{
        GnssSignal, HardwareValue, InputSpec, IntegerRange, PanelTransfer, optical::OpticalChip,
    },
};

#[derive(Subcommand)]
pub enum Command {
    #[command(flatten)]
    Input(Input),
    /// 面板可见性、亮度和帧传输统计
    Display(crate::Output),
    /// 马达触发、完成和拒绝情况
    Haptic(crate::Output),
    /// 查看光学传感器，或提交采样数据
    #[command(args_conflicts_with_subcommands = true)]
    Optical {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        #[command(subcommand)]
        action: Option<Optical>,
    },
}

#[derive(Subcommand)]
pub enum Optical {
    /// 按 Hz 循环输入一组 24 位 ADC 样本
    Signal {
        rate_hz: u32,
        #[arg(required=true,num_args=1..)]
        samples: Vec<u32>,
    },
    /// 整批提交带接收器和时隙标记的 32 位转换字
    Enqueue {
        #[arg(required=true,num_args=1..)]
        words: Vec<u32>,
    },
    /// 停止循环输入，保留已入队数据
    Clear,
}

#[derive(Subcommand)]
pub enum Input {
    /// 三轴加速度，单位 mg，每轴 ±16000
    #[command(allow_negative_numbers = true)]
    Acceleration { x: i16, y: i16, z: i16 },
    /// 三轴角速度，单位毫度/秒，每轴 ±2000000
    #[command(allow_negative_numbers = true)]
    Gyroscope { x: i32, y: i32, z: i32 },
    /// 三轴磁场，单位 nT，每轴 ±4912000
    #[command(allow_negative_numbers = true)]
    Magnetic { x: i32, y: i32, z: i32 },
    /// 同时设置加速度、角速度、磁场，依次为 mg、毫度/秒、nT
    #[command(allow_negative_numbers = true)]
    Motion {
        ax: i16,
        ay: i16,
        az: i16,
        gx: i32,
        gy: i32,
        gz: i32,
        mx: i32,
        my: i32,
        mz: i32,
    },
    /// 绝对气压 30000..110000 Pa，温度为百分之一摄氏度
    #[command(allow_negative_numbers = true)]
    Barometer { pa: u32, centi_c: i16 },
    /// 两个环境光通道的原始计数，各 0..65535
    Light { channel0: u16, channel1: u16 },
    /// 接入或拔出外部电源
    Power { state: Switch },
    /// 电量，0..100
    BatteryLevel { percent: u8 },
    /// 电池端电压 3200..4450 mV、负载 0..600 mA
    Battery { mv: u16, load_ma: u16 },
    /// 芯片温度原始码 0..1023
    Temperature { code: u16 },
    /// 定位信号，依次为纬度和经度（微度）、高度（分米）、速度（厘米/秒）、航向（十分之一度）
    #[command(allow_negative_numbers = true)]
    Gnss {
        latitude_udeg: i32,
        longitude_udeg: i32,
        altitude_dm: i32,
        speed_cms: u16,
        course_deci_deg: u16,
    },
    /// 模拟定位信号丢失
    GnssOff,
}

impl From<Input> for HardwareInput {
    fn from(command: Input) -> Self {
        match command {
            Input::Acceleration { x, y, z } => Self::Acceleration([x, y, z]),
            Input::Gyroscope { x, y, z } => Self::Gyroscope([x, y, z]),
            Input::Magnetic { x, y, z } => Self::Magnetic([x, y, z]),
            Input::Motion {
                ax,
                ay,
                az,
                gx,
                gy,
                gz,
                mx,
                my,
                mz,
            } => Self::Motion {
                mg: [ax, ay, az],
                mdps: [gx, gy, gz],
                nt: [mx, my, mz],
            },
            Input::Barometer { pa, centi_c } => Self::Barometer { pa, centi_c },
            Input::Light { channel0, channel1 } => Self::Light([channel0, channel1]),
            Input::Power { state } => Self::Power(state.enabled()),
            Input::BatteryLevel { percent } => Self::BatteryLevel(percent),
            Input::Battery { mv, load_ma } => Self::Battery { mv, load_ma },
            Input::Temperature { code } => Self::Temperature(code),
            Input::Gnss {
                latitude_udeg,
                longitude_udeg,
                altitude_dm,
                speed_cms,
                course_deci_deg,
            } => Self::Gnss(Some(GnssFix {
                latitude_udeg,
                longitude_udeg,
                altitude_dm,
                speed_cms,
                course_deci_deg,
            })),
            Input::GnssOff => Self::Gnss(None),
        }
    }
}

fn range(r: IntegerRange) -> String {
    let bounds = if r.min == -r.max {
        format!("±{}", r.max)
    } else {
        format!("{}..{}", r.min, r.max)
    };
    if r.count == 1 {
        bounds
    } else {
        format!("{bounds} × {}", r.count)
    }
}

fn columns(c: HardwareCapability) -> Vec<String> {
    let (units, limits) = match c.input {
        InputSpec::Boolean => ("-".into(), "on / off".into()),
        InputSpec::Integer(r) => (r.unit.into(), range(r)),
        InputSpec::Object { fields, nullable } => {
            let units = fields
                .iter()
                .map(|f| f.range.unit)
                .collect::<Vec<_>>()
                .join(", ");
            let mut limits = fields
                .iter()
                .map(|f| range(f.range))
                .collect::<Vec<_>>()
                .join(", ");
            if nullable {
                limits.push_str(" / gnss-off");
            }
            (units, limits)
        }
    };
    vec![c.kind.replace('_', "-"), units, limits]
}

fn current(value: HardwareValue<GnssSignal>) -> String {
    use HardwareValue::*;
    match value {
        Acceleration(axes) => format!("{axes:?}"),
        Gyroscope(axes) | Magnetic(axes) => format!("{axes:?}"),
        Motion { mg, mdps, nt } => format!("{mg:?}, {mdps:?}, {nt:?}"),
        Barometer { pa, centi_c } => format!("{pa}, {centi_c}"),
        Light(channels) => format!("{channels:?}"),
        BatteryLevel(percent) => percent.to_string(),
        Power(connected) => if connected { "on" } else { "off" }.into(),
        Battery { mv, load_ma } => format!("{mv}, {load_ma}"),
        Temperature(code) => code.to_string(),
        Gnss(s) => if s.signal { "有信号" } else { "无信号" }.into(),
    }
}

fn transfer_stats(transfer: PanelTransfer) {
    match transfer {
        PanelTransfer::Lcdc(s) => {
            println!(
                "LCDC  {}  {}  {}  面板复位 {} 次",
                if s.sleeping { "休眠中" } else { "已唤醒" },
                if s.display_on {
                    "显示已开"
                } else {
                    "显示已关"
                },
                if s.frame_busy {
                    "传输中"
                } else {
                    "传输空闲"
                },
                s.panel_resets
            );
            println!(
                "帧传输  发起 {}  完成 {}  忙时拒绝 {}  累计 {} 像素",
                s.starts, s.done, s.busy_rejections, s.pixels
            );
            println!(
                "TE 同步  {}  脉冲 {} 次",
                if s.te_enabled {
                    "已开启"
                } else {
                    "已关闭"
                },
                s.te_pulses
            );
            if let Some(control) = s.control_display {
                println!("显示控制  {control:#04x}");
            }
            if let Some(region) = s.last_region {
                println!(
                    "最近传输区域  ({}, {})  {} × {} 像素",
                    region.x, region.y, region.width, region.height
                );
            }
            for (label, time) in [
                ("最近变化", Some(s.last_change_us)),
                ("最近开始传输", s.last_start_us),
                ("最近完成传输", s.last_done_us),
                ("最近合成", s.last_compose_us),
            ] {
                if let Some(us) = time {
                    println!("{label}  {us} μs");
                }
            }
        }
        PanelTransfer::Dpu(s) => {
            println!(
                "DPU  {}  {}  高亮模式 {}  级别 {}",
                if s.panel_power {
                    "已供电"
                } else {
                    "未供电"
                },
                if s.panel_valid_frame {
                    "有有效帧"
                } else {
                    "无有效帧"
                },
                s.panel_hbm_mode,
                s.panel_hbm_level
            );
            println!(
                "帧传输  提交 {}  错误 {}  DSI 包 {}",
                s.frame_submits, s.frame_errors, s.dsi_packets
            );
        }
    }
}

pub async fn run(device: &Device, command: Option<Command>, json: bool) -> Result<()> {
    if let Some(command) = command {
        let session = device.session()?;
        match command {
            Command::Input(input) => {
                session.set_hardware(input.into()).await?;
                println!("硬件已接收输入");
            }
            Command::Display(output) => {
                let panel = session.display_status().await?;
                if output.json {
                    return crate::json(&panel);
                }
                println!(
                    "面板  {}  {}  合成 {} 帧  设备时间 {} μs",
                    if panel.visible { "可见" } else { "不可见" },
                    if panel.idle {
                        "空闲模式"
                    } else {
                        "正常模式"
                    },
                    panel.composed,
                    panel.virtual_us
                );
                if let (Some(raw), Some(bits)) = (panel.brightness, panel.brightness_bits) {
                    println!("面板亮度  {raw}（{bits} 位原始值）");
                }
                println!(
                    "复位代次  {}  复位线低电平  {}",
                    panel.boot_generation,
                    super::yes_no(Some(panel.reset_low))
                );
                transfer_stats(panel.transfer);
            }
            Command::Haptic(output) => {
                let h = session.haptic_status().await?;
                if output.json {
                    return crate::json(&h);
                }
                println!(
                    "马达  {}  触发 {}  完成 {}  停止 {}  错误 {}",
                    if h.active { "振动中" } else { "静止" },
                    h.effects,
                    h.completed,
                    h.stopped,
                    h.errors
                );
                println!("复位代次  {}", h.boot_generation);
                if let Some(last) = h.last {
                    println!(
                        "最近波形 {}  增益 {}  开始 {} μs  已运行 {} μs  时长 {}",
                        last.wave,
                        last.gain,
                        last.start_us,
                        last.elapsed_us,
                        last.duration_us
                            .map_or_else(|| "循环".into(), |us| format!("{us} μs"))
                    );
                }
                if let Some(e) = h.last_error {
                    println!("最近拒绝  波形 {}  {} μs  {}", e.wave, e.time_us, e.reason);
                }
            }
            Command::Optical { action, json } => {
                let optical = session.optical();
                match action {
                    None => {
                        let o = optical.status().await?;
                        if json {
                            return crate::json(&o);
                        }
                        println!(
                            "{}  {}  时隙 {}  阈值 {}  队列 {}/{} 字",
                            match o.chip {
                                OpticalChip::Gh3020 => "GH3020",
                            },
                            if o.enabled { "已启用" } else { "未启用" },
                            o.slots,
                            o.threshold,
                            o.words,
                            o.capacity_words
                        );
                        println!(
                            "提交 {}  已读 {} 字节  溢出 {}  丢弃 {} 字节  循环输入 {} Hz × {} 样本",
                            o.submitted,
                            o.read_bytes,
                            o.overruns,
                            o.discarded_bytes,
                            o.signal_rate_hz,
                            o.signal_samples
                        );
                        println!(
                            "复位代次  {}  待处理 {}  排队 {} 字节",
                            o.boot_generation, o.pending, o.queued_bytes
                        );
                        crate::table(
                            &["时隙", "接收器", "分频"],
                            o.channels
                                .into_iter()
                                .map(|c| {
                                    vec![
                                        c.slot.to_string(),
                                        c.rx.to_string(),
                                        c.divider.to_string(),
                                    ]
                                })
                                .collect(),
                        )?;
                    }
                    Some(Optical::Signal { rate_hz, samples }) => {
                        optical.set_signal(rate_hz, &samples).await?;
                        println!("已设置循环输入  {rate_hz} Hz  {} 样本", samples.len());
                    }
                    Some(Optical::Enqueue { words }) => {
                        optical.enqueue_samples(&words).await?;
                        println!("已提交 {} 个转换字", words.len());
                    }
                    Some(Optical::Clear) => {
                        optical.clear_signal().await?;
                        println!("已停止循环输入");
                    }
                }
            }
        }
        return Ok(());
    }

    let readings = match device.session() {
        Ok(session) => {
            let p = session.peripherals().await?;
            let readings = session.hardware().await?;
            if json {
                return crate::json(&serde_json::json!({"peripherals":p,"readings":readings}));
            }
            let mut names = vec![];
            if p.display {
                names.push("显示");
            }
            if p.haptic {
                names.push("振动");
            }
            if let Some(OpticalChip::Gh3020) = p.optical {
                names.push("光学 GH3020");
            }
            if p.audio {
                names.push("音频");
            }
            if p.speaker {
                names.push("独立扬声器");
            }
            println!("运行中外设  {}", names.join("、"));
            readings
        }
        Err(e)
            if matches!(
                e.downcast_ref::<InstanceError>(),
                Some(InstanceError::NotRunning)
            ) =>
        {
            if json {
                return crate::json(&serde_json::json!({"capabilities":device.model().hardware()}));
            }
            println!("实例已停止，以下为该机型可设置的输入");
            crate::table(
                &["输入", "单位", "范围"],
                device.model().hardware().into_iter().map(columns).collect(),
            )?;
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    crate::table(
        &["输入", "单位", "范围", "当前值", "采样数"],
        readings
            .into_iter()
            .map(|r| {
                let mut row = columns(r.value.capability());
                row.push(current(r.value));
                row.push(r.samples.map_or_else(|| "-".into(), |n| n.to_string()));
                row
            })
            .collect(),
    )?;
    println!("采样数表示模拟硬件的读取记录，不能据此判断应用是否使用了输入");
    Ok(())
}
