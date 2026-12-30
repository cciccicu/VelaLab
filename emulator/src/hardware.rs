//! Physical quantities shared by device presets, writes and readings.
use crate::{ErrorCode, Model, RawHardware, Session};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub mod audio;
pub(crate) mod io;
pub mod optical;
mod output;

pub use io::Peripherals;
pub use output::{
    DisplayStatus, DpuStatus, HapticEffect, HapticError, HapticStatus, LcdcStatus, PanelTransfer,
    Region,
};

/// Simulated WGS84 coordinates and motion at one receiver epoch.
/// A sample is repeated until changed. No access to the host location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GnssFix {
    pub latitude_udeg: i32,
    pub longitude_udeg: i32,
    pub altitude_dm: i32,
    pub speed_cms: u16,
    pub course_deci_deg: u16,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GnssSignal {
    pub signal: bool,
}

/// For GNSS, `None` simulates signal loss.
pub type HardwareInput = HardwareValue<Option<GnssFix>>;

/// Values use chip coordinates. Motion updates all nine axes as one sample.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum HardwareValue<G> {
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
    /// Write a fix or null. The receiver only reports signal presence.
    Gnss(G),
}

/// Inclusive bounds per component. Count 1 denotes a scalar, otherwise a fixed array.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct IntegerRange {
    pub min: i32,
    pub max: i32,
    pub unit: &'static str,
    pub count: u8,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct InputField {
    pub name: &'static str,
    #[serde(flatten)]
    pub range: IntegerRange,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum InputSpec {
    Boolean,
    Integer(IntegerRange),
    /// All named fields are required. Nullable permits null for the entire input.
    Object {
        fields: &'static [InputField],
        nullable: bool,
    },
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct HardwareCapability {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub input: InputSpec,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct HardwareReading {
    #[serde(flatten)]
    pub value: HardwareValue<GnssSignal>,
    /// Accepted write format. GNSS reads only report signal presence.
    pub input: InputSpec,
    /// Peripheral conversions, not evidence of application consumption.
    pub samples: Option<u64>,
}

const fn field(
    name: &'static str,
    unit: &'static str,
    min: i32,
    max: i32,
    count: u8,
) -> InputField {
    InputField {
        name,
        range: IntegerRange {
            min,
            max,
            unit,
            count,
        },
    }
}

const MG: InputField = field("mg", "mg", -16_000, 16_000, 3);
const MDPS: InputField = field("mdps", "mdps", -2_000_000, 2_000_000, 3);
const NT: InputField = field("nt", "nT", -4_912_000, 4_912_000, 3);
const PA: InputField = field("pa", "Pa", 30_000, 110_000, 1);
const CENTI_C: InputField = field("centi_c", "0.01 °C", -4000, 8500, 1);
const PERCENT: InputField = field("battery_level", "%", 0, 100, 1);
const MV: InputField = field("mv", "mV", 3200, 4450, 1);
const LOAD_MA: InputField = field("load_ma", "mA", 0, 600, 1);
const PVT: InputField = field("temperature", "raw", 0, 1023, 1);
const ADC: InputField = field("light", "ADC", 0, u16::MAX as i32, 2);
const LATITUDE: InputField = field("latitude_udeg", "µ°", -90_000_000, 90_000_000, 1);
const LONGITUDE: InputField = field("longitude_udeg", "µ°", -180_000_000, 180_000_000, 1);
const ALTITUDE: InputField = field("altitude_dm", "dm", -10_000, 100_000, 1);
const SPEED: InputField = field("speed_cms", "cm/s", 0, 10_000, 1);
const COURSE: InputField = field("course_deci_deg", "0.1°", 0, 3599, 1);

const fn integer(kind: &'static str, field: InputField) -> HardwareCapability {
    HardwareCapability {
        kind,
        input: InputSpec::Integer(field.range),
    }
}

const fn object(
    kind: &'static str,
    fields: &'static [InputField],
    nullable: bool,
) -> HardwareCapability {
    HardwareCapability {
        kind,
        input: InputSpec::Object { fields, nullable },
    }
}

const LEVEL: HardwareCapability = integer(PERCENT.name, PERCENT);
const POWER: HardwareCapability = HardwareCapability {
    kind: "power",
    input: InputSpec::Boolean,
};
const BATTERY: HardwareCapability = object("battery", &[MV, LOAD_MA], false);
const TEMPERATURE: HardwareCapability = integer(PVT.name, PVT);
const GNSS: HardwareCapability = object(
    "gnss",
    &[LATITUDE, LONGITUDE, ALTITUDE, SPEED, COURSE],
    true,
);
const ACCEL: HardwareCapability = integer("acceleration", MG);
const GYRO: HardwareCapability = integer("gyroscope", MDPS);
const MAG: HardwareCapability = integer("magnetic", NT);
const MOTION: HardwareCapability = object("motion", &[MG, MDPS, NT], false);
const LIGHT: HardwareCapability = integer(ADC.name, ADC);
const BARO: HardwareCapability = object("barometer", &[PA, CENTI_C], false);

impl<G> HardwareValue<G> {
    pub fn capability(&self) -> HardwareCapability {
        match self {
            Self::BatteryLevel(_) => LEVEL,
            Self::Power(_) => POWER,
            Self::Battery { .. } => BATTERY,
            Self::Temperature(_) => TEMPERATURE,
            Self::Gnss(_) => GNSS,
            Self::Acceleration(_) => ACCEL,
            Self::Gyroscope(_) => GYRO,
            Self::Magnetic(_) => MAG,
            Self::Motion { .. } => MOTION,
            Self::Light(_) => LIGHT,
            Self::Barometer { .. } => BARO,
        }
    }
}

impl Model {
    fn hardware_inputs(&self) -> impl Iterator<Item = HardwareCapability> {
        let platform: &[HardwareCapability] = if self.is_xring() {
            &[BATTERY, POWER, TEMPERATURE, GNSS]
        } else if self.sensors.gnss.is_some() {
            &[LEVEL, POWER, GNSS]
        } else {
            &[LEVEL, POWER]
        };
        let sensors = self.sensors;
        platform
            .iter()
            .copied()
            .chain(sensors.imu.then_some([ACCEL, GYRO]).into_iter().flatten())
            .chain(sensors.compass.then_some(MAG))
            .chain((sensors.imu && sensors.compass).then_some(MOTION))
            .chain(sensors.light.then_some(LIGHT))
            .chain(sensors.barometer.then_some(BARO))
    }

    fn supports(&self, input: HardwareCapability) -> bool {
        self.hardware_inputs().any(|capability| capability == input)
    }

    pub fn hardware(&self) -> Vec<HardwareCapability> {
        self.hardware_inputs().collect()
    }
}

impl InputField {
    fn check(self, value: impl Into<i64>) -> Result<()> {
        let IntegerRange { min, max, unit, .. } = self.range;
        let value = value.into();
        ensure!(
            (i64::from(min)..=i64::from(max)).contains(&value),
            ErrorCode::InvalidArgument.with_message(format!(
                "{} = {value} 超出范围 {min}..{max} {unit}",
                self.name
            ))
        );
        Ok(())
    }

    fn check_axes(self, axes: [impl Into<i64>; 3]) -> Result<()> {
        axes.into_iter().try_for_each(|value| self.check(value))
    }
}

impl HardwareInput {
    pub(crate) fn validate(self, model: &Model) -> Result<()> {
        let capability = self.capability();
        ensure!(
            model.supports(capability),
            ErrorCode::Unsupported
                .with_message(format!("{} 不支持输入 {}", model.board, capability.kind))
        );
        match self {
            Self::Acceleration(axes) => MG.check_axes(axes),
            Self::Gyroscope(axes) => MDPS.check_axes(axes),
            Self::Magnetic(axes) => NT.check_axes(axes),
            Self::Motion { mg, mdps, nt } => {
                MG.check_axes(mg)?;
                MDPS.check_axes(mdps)?;
                NT.check_axes(nt)
            }
            Self::Barometer { pa, centi_c } => {
                PA.check(pa)?;
                CENTI_C.check(centi_c)
            }
            Self::BatteryLevel(percent) => PERCENT.check(percent),
            Self::Battery { mv, load_ma } => {
                MV.check(mv)?;
                LOAD_MA.check(load_ma)
            }
            Self::Temperature(code) => PVT.check(code),
            Self::Gnss(Some(fix)) => {
                LATITUDE.check(fix.latitude_udeg)?;
                LONGITUDE.check(fix.longitude_udeg)?;
                ALTITUDE.check(fix.altitude_dm)?;
                SPEED.check(fix.speed_cms)?;
                COURSE.check(fix.course_deci_deg)
            }
            // Light channels already span the entire u16 domain.
            Self::Light(_) | Self::Power(_) | Self::Gnss(None) => Ok(()),
        }
    }
}

impl Session {
    pub async fn hardware(&self) -> Result<Vec<HardwareReading>> {
        use HardwareValue::*;
        let mut out = Vec::new();
        let mut add = |value: HardwareValue<GnssSignal>, samples| {
            // A QEMU status block can include counters for absent peripherals.
            // Keep the full block available through raw_hardware().
            let capability = value.capability();
            if !self.model().supports(capability) {
                return;
            }
            out.push(HardwareReading {
                input: capability.input,
                value,
                samples,
            })
        };
        let (motion, gnss) = match self.raw_hardware().await? {
            RawHardware::Bes {
                battery_percent,
                power_connected,
                gnss,
                readings,
            } => {
                add(BatteryLevel(battery_percent), None);
                add(Power(power_connected), None);
                (readings, gnss)
            }
            RawHardware::Xring {
                battery_mv,
                battery_load_ma,
                power_connected,
                pvt_input,
                pvt_samples,
                gnss,
                readings,
                ..
            } => {
                add(
                    Battery {
                        mv: battery_mv,
                        load_ma: battery_load_ma,
                    },
                    None,
                );
                add(Power(power_connected), None);
                add(Temperature(pvt_input), Some(pvt_samples));
                (Some(readings), Some(gnss))
            }
        };
        if let Some(receiver) = gnss {
            add(
                Gnss(GnssSignal {
                    signal: receiver.signal,
                }),
                Some(receiver.samples),
            );
        }
        if let Some(m) = motion {
            // imu_samples includes gyroscope activity; it is not an accelerometer counter.
            let mg = m.acceleration_mg;
            let mdps = m.angular_rate_mdps;
            add(Acceleration(mg), None);
            add(Gyroscope(mdps), Some(m.gyro_samples));
            if let Some(nt) = m.magnetic_nt {
                add(Magnetic(nt), m.mag_samples);
                add(Motion { mg, mdps, nt }, None);
            }
            if let Some(light) = m.light_adc {
                add(Light(light), m.light_samples);
            }
            if let (Some(pa), Some(centi_c)) = (m.baro_pa, m.baro_centi_c) {
                add(Barometer { pa, centi_c }, m.baro_samples);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MODELS;

    #[test]
    fn board_input_and_validation_share_the_same_coordinates() {
        use HardwareValue::*;

        for model in MODELS {
            let kinds = model
                .hardware()
                .into_iter()
                .map(|c| c.kind)
                .collect::<Vec<_>>();
            let has = |kind| kinds.contains(&kind);
            assert_eq!(
                has("motion"),
                has("acceleration") && has("gyroscope") && has("magnetic")
            );
            assert_ne!(has("battery_level"), has("battery"));
            for value in [
                HardwareInput::Acceleration([-16000, 0, 16000]),
                Gyroscope([-2000000, 0, 2000000]),
                Magnetic([-4912000, 0, 4912000]),
                Motion {
                    mg: [0; 3],
                    mdps: [0; 3],
                    nt: [0; 3],
                },
                Light([0, u16::MAX]),
                Barometer {
                    pa: 30000,
                    centi_c: -4000,
                },
                Barometer {
                    pa: 110000,
                    centi_c: 8500,
                },
                BatteryLevel(100),
                Power(true),
                Battery {
                    mv: 3200,
                    load_ma: 600,
                },
                Temperature(1023),
                Gnss(None),
            ] {
                assert_eq!(
                    value.validate(model).is_ok(),
                    has(value.capability().kind),
                    "{} {value:?}",
                    model.board
                );
            }
            if model.sensors.barometer {
                assert!(has("motion") && has("light") && has("barometer"));
                for value in [
                    HardwareInput::Motion {
                        mg: [0; 3],
                        mdps: [0; 3],
                        nt: [0, 0, 4912001],
                    },
                    Barometer {
                        pa: 29999,
                        centi_c: 0,
                    },
                    Barometer {
                        pa: 110000,
                        centi_c: 8501,
                    },
                ] {
                    assert!(value.validate(model).is_err(), "{} {value:?}", model.board);
                }
            }
        }
    }
}
