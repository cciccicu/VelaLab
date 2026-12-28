//! Physical inputs reach emulated peripherals. Firmware owns sampling, calibration and policy.
use crate::{Device, Model, model::SensorSet, qmp, worker};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::{Duration, timeout};

/// Simulated WGS84 coordinates and motion at one receiver epoch.
/// A sample is repeated until changed. No access to the host location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema, clap::Args))]
#[serde(deny_unknown_fields)]
pub struct GnssFix {
    #[cfg_attr(feature = "api", arg(allow_negative_numbers = true))]
    pub latitude_udeg: i32,
    #[cfg_attr(feature = "api", arg(allow_negative_numbers = true))]
    pub longitude_udeg: i32,
    #[cfg_attr(feature = "api", arg(allow_negative_numbers = true))]
    pub altitude_dm: i32,
    pub speed_cms: u16,
    pub course_deci_deg: u16,
}

impl GnssFix {
    fn checked(self) -> Result<[i32; 5]> {
        ensure!(
            self.latitude_udeg.unsigned_abs() <= 90_000_000
                && self.longitude_udeg.unsigned_abs() <= 180_000_000,
            "纬度须在 ±90 度内，经度须在 ±180 度内，输入单位为微度"
        );
        ensure!(
            (-10_000..=100_000).contains(&self.altitude_dm),
            "高度须在 -10000 到 100000 分米内"
        );
        ensure!(
            self.speed_cms <= 10_000 && self.course_deci_deg < 3600,
            "速度须在 0 到 10000 厘米/秒内，航向须在 0 到 3599 个十分之一度内"
        );
        Ok([
            self.latitude_udeg,
            self.longitude_udeg,
            self.altitude_dm,
            self.speed_cms.into(),
            self.course_deci_deg.into(),
        ])
    }
}

/// Values use chip coordinates. Motion updates all nine axes as one sample.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub enum SensorInput {
    /// x, y, z in mg (±16000).
    Acceleration([i16; 3]),
    /// x, y, z in millidegrees per second (±2000000).
    Gyroscope([i32; 3]),
    /// x, y, z in nT (±4912000).
    Magnetic([i32; 3]),
    Motion {
        mg: [i16; 3],
        mdps: [i32; 3],
        nt: [i32; 3],
    },
    /// Pressure in Pa and temperature in hundredths of a degree Celsius.
    Barometer { pa: u32, centi_c: i16 },
    /// Two raw light channels, not lux.
    Light([u16; 2]),
    /// BES fuel gauge input, 0..100.
    BatteryLevel(u8),
    /// Whether the external power supply is connected.
    Power(bool),
    /// XRING cell voltage and load. The guest computes charge.
    Battery { mv: u16, load_ma: u16 },
    /// XRING on-chip thermal monitor input, 0..1023.
    Temperature(u16),
    /// XRING simulated coordinates. Use null for signal loss.
    Gnss(Option<GnssFix>),
}

/// Physical inputs and conversion counters. A counter advances when the
/// chip samples the input; it does not imply an app consumed the sample.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct MotionReadings {
    pub virtual_ms: u64,
    pub acceleration_mg: [i16; 3],
    pub angular_rate_mdps: [i32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magnetic_nt: Option<[i32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light_adc: Option<[u16; 2]>,
    pub imu_samples: u64,
    pub gyro_samples: u64,
    pub imu_fifo_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mag_samples: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mag_consumed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light_samples: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baro_pa: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baro_centi_c: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baro_samples: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(tag = "platform", rename_all = "lowercase")]
pub enum SensorInputs {
    Bes {
        battery_percent: u8,
        power_connected: bool,
        readings: Option<MotionReadings>,
    },
    Xring {
        battery_mv: u16,
        battery_load_ma: u16,
        power_connected: bool,
        charger_active: bool,
        pvt_input: u16,
        pvt_samples: u64,
        gnss_signal: bool,
        gnss_samples: u64,
        readings: MotionReadings,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Physical {
    Read,
    Set(SensorInput),
    Crown(i16),
}

fn check_motion(mg: [i16; 3], mdps: [i32; 3], nt: [i32; 3]) -> Result<()> {
    ensure!(
        mg.iter().all(|n| n.unsigned_abs() <= 16000),
        "每轴加速度须在 ±16000 mg 内"
    );
    ensure!(
        mdps.iter().all(|n| n.unsigned_abs() <= 2_000_000),
        "每轴角速度须在 ±2000000 毫度/秒内"
    );
    ensure!(
        nt.iter().all(|n| n.unsigned_abs() <= 4_912_000),
        "每轴磁场强度须在 ±4912000 nT 内"
    );
    Ok(())
}

impl SensorInput {
    fn property(self, model: &Model) -> Result<(&'static str, Value)> {
        let xring = model.is_xring();
        let supported = match self {
            Self::BatteryLevel(_) => !xring,
            Self::Power(_) => true,
            Self::Battery { .. } | Self::Gnss(_) | Self::Temperature(_) => xring,
            Self::Barometer { .. } => {
                matches!(
                    model.sensors,
                    SensorSet::ImuAndEnvironment { barometer: true }
                )
            }
            Self::Acceleration(_) | Self::Gyroscope(_) => model.sensors != SensorSet::PowerOnly,
            Self::Magnetic(_) | Self::Motion { .. } | Self::Light(_) => {
                matches!(model.sensors, SensorSet::ImuAndEnvironment { .. })
            }
        };
        ensure!(
            supported,
            "{} 不支持该输入，请先查看设备传感器列表",
            model.board
        );
        Ok(match self {
            Self::Gnss(None) => ("gnss-fix", json!([])),
            Self::Gnss(Some(fix)) => ("gnss-fix", json!(fix.checked()?)),
            Self::Acceleration(axes) => {
                check_motion(axes, [0; 3], [0; 3])?;
                ("acceleration-mg", json!(axes))
            }
            Self::Gyroscope(axes) => {
                check_motion([0; 3], axes, [0; 3])?;
                ("angular-rate-mdps", json!(axes))
            }
            Self::Magnetic(axes) => {
                check_motion([0; 3], [0; 3], axes)?;
                ("magnetic-nt", json!(axes))
            }
            Self::Motion { mg, mdps, nt } => {
                check_motion(mg, mdps, nt)?;
                (
                    "motion-sample",
                    json!([mg.map(i32::from), mdps, nt].concat()),
                )
            }
            Self::Barometer { pa, centi_c } => {
                ensure!(
                    (30_000..=110_000).contains(&pa) && (-4000..=8500).contains(&centi_c),
                    "气压须为 30000 到 110000 Pa，温度须为 -4000 到 8500 百分之一摄氏度"
                );
                ("barometer", json!([pa, centi_c]))
            }
            Self::Light(channels) => ("light-adc", json!(channels)),
            Self::Temperature(code) => {
                ensure!(code <= 1023, "芯片温度原始码须为 0 到 1023");
                ("pvt-input", json!(code))
            }
            Self::BatteryLevel(percent) => {
                ensure!(percent <= 100, "电量须为 0 到 100");
                ("battery-level", json!(percent))
            }
            Self::Power(online) => (
                if xring { "vbus" } else { "battery-charging" },
                json!(online),
            ),
            Self::Battery { mv, load_ma } => {
                ensure!(
                    (3200..=4450).contains(&mv) && load_ma <= 600,
                    "电池端电压须为 3200 到 4450 mV，负载须为 0 到 600 mA"
                );
                ("battery", json!([mv, load_ma]))
            }
        })
    }
}

impl SensorInputs {
    async fn read(model: &Model, q: &mut qmp::Socket) -> Result<Self> {
        let get = |name: &str| ("qom-get", json!({"path":"/machine","property":name}));
        if model.is_xring() {
            let [status] = q.commands([get("xring-status")]).await?;
            #[derive(Deserialize)]
            struct Status {
                battery_mv: u16,
                battery_load_ma: u16,
                vbus: bool,
                charger_active: bool,
                pvt_input: u16,
                pvt_samples: u64,
                gnss_signal: bool,
                gnss_samples: u64,
                #[serde(flatten)]
                readings: MotionReadings,
            }
            let mut s: Status = serde_json::from_value(status).context("玄戒传感器状态格式无效")?;
            // XRING also counts bus accesses for boards without a barometer.
            if s.readings.baro_pa.is_none() {
                s.readings.baro_samples = None;
            }
            Ok(Self::Xring {
                battery_mv: s.battery_mv,
                battery_load_ma: s.battery_load_ma,
                power_connected: s.vbus,
                charger_active: s.charger_active,
                pvt_input: s.pvt_input,
                pvt_samples: s.pvt_samples,
                gnss_signal: s.gnss_signal,
                gnss_samples: s.gnss_samples,
                readings: s.readings,
            })
        } else {
            let power = [get("battery-level"), get("battery-charging")];
            let (percent, connected, readings) = if model.sensors != SensorSet::PowerOnly {
                let [level, charging] = power;
                let [p, c, s] = q.commands([level, charging, get("sensor-status")]).await?;
                (
                    p,
                    c,
                    Some(serde_json::from_value(s).context("BES 传感器状态格式无效")?),
                )
            } else {
                let [p, c] = q.commands(power).await?;
                (p, c, None)
            };
            Ok(Self::Bes {
                battery_percent: serde_json::from_value(percent)?,
                power_connected: serde_json::from_value(connected)?,
                readings,
            })
        }
    }
}

impl Physical {
    pub(crate) async fn submit(
        self,
        model: &Model,
        q: &mut qmp::Socket,
    ) -> Result<Option<SensorInputs>> {
        let (property, value) = match self {
            Self::Read => return SensorInputs::read(model, q).await.map(Some),
            Self::Set(input) => input.property(model)?,
            Self::Crown(counts) => {
                ensure!(model.is_xring(), "设备不支持原始表冠位移");
                ensure!(
                    (1..=2046).contains(&counts.unsigned_abs()),
                    "表冠位移的绝对值须为 1 到 2046 个计数"
                );
                ("crown-delta", json!(counts))
            }
        };
        let status = q.execute("query-status", json!({})).await?;
        ensure!(status["status"] == "running", "QEMU 未运行");
        q.execute(
            "qom-set",
            json!({"path":"/machine","property":property,"value":value}),
        )
        .await
        .with_context(|| format!("QMP 写入 {property}"))?;
        Ok(None)
    }
}

impl Device {
    async fn physical(&self, event: Physical) -> Result<Option<SensorInputs>> {
        let run = self.active()?;
        timeout(
            Duration::from_secs(3),
            worker::request(&run, worker::Request::Physical(event)),
        )
        .await
        .with_context(|| format!("{} 等待设备传感器响应超时", self.name))?
    }

    /// Read the current physical inputs and conversion counters from the hardware model.
    pub async fn sensor_inputs(&self) -> Result<SensorInputs> {
        self.physical(Physical::Read)
            .await?
            .context("未返回传感器状态")
    }

    /// Updates the inputs, without triggering a sample, interrupt or guest event.
    pub async fn set_sensor(&self, input: SensorInput) -> Result<()> {
        self.physical(Physical::Set(input)).await?;
        Ok(())
    }

    /// Raw counts for the optical sensor. The driver chooses whether to sample.
    pub async fn xring_crown(&self, counts: i16) -> Result<()> {
        self.physical(Physical::Crown(counts)).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnss_input_units_and_bounds() -> Result<()> {
        let fix = GnssFix {
            latitude_udeg: -90_000_000,
            longitude_udeg: 180_000_000,
            altitude_dm: -10_000,
            speed_cms: 10_000,
            course_deci_deg: 3599,
        };
        assert_eq!(
            fix.checked()?,
            [-90_000_000, 180_000_000, -10000, 10000, 3599]
        );
        for bad in [
            GnssFix {
                latitude_udeg: i32::MIN,
                ..fix
            },
            GnssFix {
                longitude_udeg: 180_000_001,
                ..fix
            },
            GnssFix {
                altitude_dm: -10_001,
                ..fix
            },
            GnssFix {
                altitude_dm: 100_001,
                ..fix
            },
            GnssFix {
                speed_cms: 10_001,
                ..fix
            },
            GnssFix {
                course_deci_deg: 3600,
                ..fix
            },
        ] {
            assert!(bad.checked().is_err());
        }
        Ok(())
    }
}
