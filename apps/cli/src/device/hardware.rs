use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use emulator::{
    Device, GnssFix, HardwareCapability, HardwareInput, InstanceError,
    hardware::{GnssSignal, HardwareValue, InputSpec, IntegerRange},
};

#[derive(Subcommand)]
pub enum Command {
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
    Power { state: Power },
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

#[derive(Clone, Copy, ValueEnum)]
pub enum Power {
    On,
    Off,
}

impl From<Command> for HardwareInput {
    fn from(command: Command) -> Self {
        match command {
            Command::Acceleration { x, y, z } => Self::Acceleration([x, y, z]),
            Command::Gyroscope { x, y, z } => Self::Gyroscope([x, y, z]),
            Command::Magnetic { x, y, z } => Self::Magnetic([x, y, z]),
            Command::Motion {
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
            Command::Barometer { pa, centi_c } => Self::Barometer { pa, centi_c },
            Command::Light { channel0, channel1 } => Self::Light([channel0, channel1]),
            Command::Power { state } => Self::Power(matches!(state, Power::On)),
            Command::BatteryLevel { percent } => Self::BatteryLevel(percent),
            Command::Battery { mv, load_ma } => Self::Battery { mv, load_ma },
            Command::Temperature { code } => Self::Temperature(code),
            Command::Gnss {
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
            Command::GnssOff => Self::Gnss(None),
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

pub async fn run(device: &Device, command: Option<Command>) -> Result<()> {
    if let Some(command) = command {
        device.session()?.set_hardware(command.into()).await?;
        println!("已设置硬件输入");
        return Ok(());
    }

    let readings = match device.session() {
        Ok(session) => session.hardware().await?,
        Err(e)
            if matches!(
                e.downcast_ref::<InstanceError>(),
                Some(InstanceError::NotRunning)
            ) =>
        {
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
