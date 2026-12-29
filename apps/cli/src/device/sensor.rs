use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use emulator::{GnssFix, MotionReadings, SensorInput, SensorInputs, Session};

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
    /// BES 电量，0..100
    BatteryLevel { percent: u8 },
    /// 玄戒电池端电压 3200..4450 mV、负载 0..600 mA
    Battery { mv: u16, load_ma: u16 },
    /// 玄戒芯片温度原始码 0..1023
    Temperature { code: u16 },
    /// 玄戒定位信号，依次为纬度和经度（微度）、高度（分米）、速度（厘米/秒）、航向（十分之一度）
    #[command(allow_negative_numbers = true)]
    Gnss {
        latitude_udeg: i32,
        longitude_udeg: i32,
        altitude_dm: i32,
        speed_cms: u16,
        course_deci_deg: u16,
    },
    /// 模拟玄戒定位信号丢失
    GnssOff,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Power {
    On,
    Off,
}

impl From<Command> for SensorInput {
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

fn motion(s: MotionReadings) {
    println!(
        "acceleration  {:?} mg  采样 {}",
        s.acceleration_mg, s.imu_samples
    );
    println!(
        "gyroscope     {:?} 毫度/秒  采样 {}",
        s.angular_rate_mdps, s.gyro_samples
    );
    if let (Some(field), Some(samples)) = (s.magnetic_nt, s.mag_samples) {
        println!("magnetic      {field:?} nT  采样 {samples}");
        println!("motion        同时设置以上九轴");
    }
    if let (Some(light), Some(samples)) = (s.light_adc, s.light_samples) {
        println!("light         {light:?} ADC  采样 {samples}");
    }
    if let (Some(pa), Some(t), Some(samples)) = (s.baro_pa, s.baro_centi_c, s.baro_samples) {
        println!(
            "barometer     {pa} Pa  {:.2} °C  采样 {}",
            f64::from(t) / 100.0,
            samples
        );
    }
}

pub async fn run(session: &Session, command: Option<Command>) -> Result<()> {
    if let Some(command) = command {
        session.set_sensor(command.into()).await?;
        println!("已设置硬件输入");
        return Ok(());
    }
    let power = match session.sensor_inputs().await? {
        SensorInputs::Bes {
            battery_percent,
            power_connected,
            readings,
        } => {
            if let Some(s) = readings {
                motion(s);
            }
            println!("battery-level {battery_percent}%");
            power_connected
        }
        SensorInputs::Xring {
            battery_mv,
            battery_load_ma,
            power_connected,
            charger_active,
            pvt_input,
            pvt_samples,
            gnss_signal,
            gnss_samples,
            readings,
        } => {
            motion(readings);
            println!(
                "battery       {battery_mv} mV  负载 {battery_load_ma} mA  {}",
                if charger_active {
                    "充电中"
                } else {
                    "未充电"
                }
            );
            println!("temperature   {pvt_input} ADC  采样 {pvt_samples}");
            println!(
                "gnss          {}  采样 {gnss_samples}",
                if gnss_signal {
                    "有信号"
                } else {
                    "无信号"
                }
            );
            power_connected
        }
    };
    println!("power         {}", if power { "on" } else { "off" });
    Ok(())
}
