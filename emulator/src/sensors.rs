//! Physical inputs reach emulated peripherals. Firmware owns sampling, calibration and policy.
use crate::{HardwareInput, Model, Session, protocol, qmp};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::timeout;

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
    /// Accelerometer conversions, independent of gyroscope clock ticks.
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
pub enum RawHardware {
    Bes {
        battery_percent: u8,
        power_connected: bool,
        #[serde(flatten)]
        gnss: Option<GnssReading>,
        readings: Option<MotionReadings>,
    },
    Xring {
        battery_mv: u16,
        battery_load_ma: u16,
        power_connected: bool,
        charger_active: bool,
        pvt_input: u16,
        pvt_samples: u64,
        #[serde(flatten)]
        gnss: GnssReading,
        readings: MotionReadings,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Physical {
    Read,
    Set(HardwareInput),
    Crown(i16),
}

const BATTERY_LEVEL: &str = "battery-level";
const CHARGING: &str = "battery-charging";

impl HardwareInput {
    fn property(self, model: &Model) -> Result<(&'static str, Value)> {
        self.validate(model)?;
        Ok(match self {
            Self::Gnss(None) => ("gnss-fix", json!([])),
            Self::Gnss(Some(fix)) => (
                "gnss-fix",
                json!([
                    fix.latitude_udeg,
                    fix.longitude_udeg,
                    fix.altitude_dm,
                    fix.speed_cms,
                    fix.course_deci_deg,
                ]),
            ),
            Self::Acceleration(axes) => ("acceleration-mg", json!(axes)),
            Self::Gyroscope(axes) => ("angular-rate-mdps", json!(axes)),
            Self::Magnetic(axes) => ("magnetic-nt", json!(axes)),
            Self::Motion { mg, mdps, nt } => (
                "motion-sample",
                json!([mg.map(i32::from), mdps, nt].concat()),
            ),
            Self::Barometer { pa, centi_c } => ("barometer", json!([pa, centi_c])),
            Self::Light(channels) => ("light-adc", json!(channels)),
            Self::Temperature(code) => ("pvt-input", json!(code)),
            Self::BatteryLevel(percent) => (BATTERY_LEVEL, json!(percent)),
            Self::Power(online) => (
                if model.is_xring() { "vbus" } else { CHARGING },
                json!(online),
            ),
            Self::Battery { mv, load_ma } => ("battery", json!([mv, load_ma])),
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GnssReading {
    #[serde(rename = "gnss_signal")]
    pub signal: bool,
    #[serde(rename = "gnss_samples")]
    pub samples: u64,
}

impl RawHardware {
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
                #[serde(flatten)]
                gnss: GnssReading,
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
                gnss: s.gnss,
                readings: s.readings,
            })
        } else {
            let power = [get(BATTERY_LEVEL), get(CHARGING)];
            let (percent, connected, readings, receiver) =
                if model.sensors.imu || model.sensors.gnss.is_some() {
                    let [level, charging] = power;
                    let [p, c, s] = q.commands([level, charging, get("sensor-status")]).await?;
                    (
                        p,
                        c,
                        model
                            .sensors
                            .imu
                            .then(|| MotionReadings::deserialize(&s))
                            .transpose()
                            .context("BES 传感器状态格式无效")?,
                        model
                            .sensors
                            .gnss
                            .map(|_| GnssReading::deserialize(&s))
                            .transpose()
                            .context("BES 缺少 GNSS 接收器状态，请检查 QEMU 版本与外设程序")?,
                    )
                } else {
                    let [p, c] = q.commands(power).await?;
                    (p, c, None, None)
                };
            Ok(Self::Bes {
                battery_percent: serde_json::from_value(percent)?,
                power_connected: serde_json::from_value(connected)?,
                readings,
                gnss: receiver,
            })
        }
    }
}

impl Physical {
    pub(crate) async fn submit(
        self,
        model: &Model,
        q: &mut qmp::Socket,
    ) -> Result<Option<RawHardware>> {
        let (property, value) = match self {
            Self::Read => return RawHardware::read(model, q).await.map(Some),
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

impl Session {
    async fn physical(&self, event: Physical) -> Result<Option<RawHardware>> {
        let run = self.active()?;
        timeout(protocol::REQUEST_TIMEOUT, protocol::physical(&run, event))
            .await
            .with_context(|| format!("{} 等待设备传感器响应超时", self.device().instance()))?
    }

    /// Read the current physical inputs and conversion counters from the hardware model.
    pub async fn raw_hardware(&self) -> Result<RawHardware> {
        self.physical(Physical::Read)
            .await?
            .context("未返回传感器状态")
    }

    /// Updates the inputs, without triggering a sample, interrupt or guest event.
    pub async fn set_hardware(&self, input: HardwareInput) -> Result<()> {
        self.physical(Physical::Set(input)).await?;
        Ok(())
    }

    /// Raw counts for the optical sensor. The driver chooses whether to sample.
    pub async fn raw_xring_crown(&self, counts: i16) -> Result<()> {
        self.physical(Physical::Crown(counts)).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GnssFix;

    #[test]
    fn bes_receiver_round_trips_with_the_raw_reading() -> Result<()> {
        let raw = RawHardware::Bes {
            battery_percent: 81,
            power_connected: true,
            readings: None,
            gnss: Some(GnssReading {
                signal: false,
                samples: 23,
            }),
        };
        let bytes = serde_json::to_vec(&raw)?;
        let decoded: RawHardware = serde_json::from_slice(&bytes)?;
        assert!(matches!(
            decoded,
            RawHardware::Bes {
                gnss: Some(GnssReading {
                    signal: false,
                    samples: 23
                }),
                ..
            }
        ));
        Ok(())
    }

    #[test]
    fn gnss_input_units_and_bounds() -> Result<()> {
        for board in [
            "o62m", "o65m", "o65", "p65", "p65gl", "n62", "n62lte", "n62car", "n62cg", "n62s",
            "n62w", "o62", "o62gl", "o62lte", "o63", "q63", "p67",
        ] {
            check_gnss_input(Model::find(board)?)?;
        }
        assert!(
            HardwareInput::Gnss(None)
                .property(Model::find("n66")?)
                .is_err()
        );
        Ok(())
    }

    fn check_gnss_input(model: &Model) -> Result<()> {
        assert_eq!(
            HardwareInput::Gnss(None).property(model)?,
            ("gnss-fix", json!([]))
        );
        let fix = GnssFix {
            latitude_udeg: -90_000_000,
            longitude_udeg: 180_000_000,
            altitude_dm: -10_000,
            speed_cms: 10_000,
            course_deci_deg: 3599,
        };
        assert_eq!(
            HardwareInput::Gnss(Some(fix)).property(model)?,
            (
                "gnss-fix",
                json!([-90_000_000, 180_000_000, -10000, 10000, 3599])
            )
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
            assert!(HardwareInput::Gnss(Some(bad)).property(model).is_err());
        }
        Ok(())
    }
}
