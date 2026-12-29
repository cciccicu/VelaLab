//! Marconi (XRING T1) devices. These use a RAM-resident AP and named GPT
//! partitions. Their H4 UART shares the isolated virtual Bluetooth controller.
mod input;
mod ota;
mod peripheral;
mod radio;

pub(crate) use ota::{RPMB, display_memory, import, validate_ap};
pub(super) use radio::{CONTROLLER_TIMEOUT, controller_ready};
pub(super) const QEMU_ARGS: &[&str] = &[
    "-bios",
    "vela_tee.bin",
    "-no-reboot",
    "-drive",
    "if=none,id=xring-nvram,format=raw,file=xring.nvram",
    "-drive",
    "if=none,id=xring-gnss,format=raw,readonly=on,file=xring-gnss.bin",
    "-drive",
    "if=none,id=xring-touch,format=raw,readonly=on,file=xring-touch.bin",
    "-drive",
    "if=none,id=xring-nfc,format=raw,readonly=on,file=xring-nfc.bin",
];

/// Counters sampled by the machine itself. These are not a UI readiness flag.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(Default))]
pub struct Diagnostics {
    pub virtual_ms: u64,
    pub mmio_reads: u64,
    pub mmio_writes: u64,
    pub last_mmio_pc: u32,
    pub last_mmio_address: u32,
    pub same_address_reads: u64,
    pub uart_bytes: u64,
    pub ap_ticks: u64,
    pub tee_ticks: u64,
    pub ap_irq_acks: u64,
    pub tee_irq_acks: u64,
    pub adc_samples: u64,
    /// PMIC identification resistor levels on AUXADC channels 3 and 4.
    pub adc_id0: u16,
    pub adc_id1: u16,
    /// External receiver observations. No coordinates in general status.
    pub gnss_powered: bool,
    pub gnss_signal: bool,
    pub gnss_starts: u64,
    pub gnss_queries: u64,
    pub gnss_samples: u64,
    pub gnss_rx_bytes: u64,
    pub gnss_errors: u64,
    pub gnss_unsupported: u64,
    /// SoC temperature ADC. Input and last converted sample are raw codes.
    pub pvt_samples: u64,
    pub pvt_reads: u64,
    pub pvt_input: u16,
    pub pvt_last: u16,
    pub vbus: bool,
    pub vbus_edges: u64,
    pub charger_reads: u64,
    pub charger_writes: u64,
    pub charger_active: bool,
    pub battery_mv: u16,
    pub battery_load_ma: u16,
    /// Positive for discharge, negative for charging the cell.
    pub battery_net_ma: i32,
    pub battery_in_raw: u64,
    pub battery_out_raw: u64,
    pub key_edges: u64,
    /// Device revisions read from each peripheral's private program.
    pub touch_version: u32,
    pub nfc_version: u32,
    /// NFCC DATA_READY line level and rising edges, no packet contents.
    pub nfc_ready: bool,
    pub nfc_ready_edges: u64,
    pub sensor_vtor: u32,
    pub sensor_ticks: u64,
    pub sensor_notifications: u64,
    pub sensor_irq_acks: u64,
    /// Last physical inputs, in chip coordinates before driver sampling.
    pub acceleration_mg: [i16; 3],
    pub angular_rate_mdps: [i32; 3],
    pub magnetic_nt: [i32; 3],
    pub imu_reads: u64,
    pub imu_writes: u64,
    pub imu_samples: u64,
    pub imu_fifo_bytes: u64,
    /// Regular samples discarded at FIFO capacity.
    pub imu_fifo_dropped: u64,
    /// BMI270 control frames queued and ACC_RANGE register reads.
    pub imu_config_frames: u64,
    pub imu_range_reads: u64,
    pub gyro_samples: u64,
    /// Completed direct reads through gyro Z, excluding FIFO transfers.
    pub gyro_data_reads: u64,
    pub mag_reads: u64,
    pub mag_writes: u64,
    pub mag_samples: u64,
    pub mag_consumed: u64,
    /// Submitted physical input. Only the S4 carries this transducer.
    pub baro_pa: Option<u32>,
    pub baro_centi_c: Option<i16>,
    pub baro_reads: u64,
    pub baro_writes: u64,
    pub baro_samples: u64,
    pub baro_active: bool,
    pub light_samples: u64,
    pub light_records: u64,
    pub panel_power: bool,
    /// DCS idle mode. The panel can show an always-on dial while the
    /// interactive display is suspended.
    pub panel_idle: bool,
    pub panel_reset_n: bool,
    pub panel_valid_frame: bool,
    pub panel_brightness: u16,
    pub panel_hbm_mode: u8,
    pub panel_hbm_level: u8,
    pub haptic_ram_bytes: u64,
    pub haptic_ram_reads: u64,
    pub haptic_effects: u64,
    pub haptic_completed: u64,
    pub haptic_duration_us: i64,
    pub haptic_wave: u8,
    pub haptic_gain: u8,
    pub haptic_errors: u64,
    pub crown_reads: u64,
    pub crown_events: u64,
    pub crown_samples: u64,
    pub hash_finals: u64,
    pub trng_fills: u64,
    pub te_errors: u64,
    pub adsp_messages: u64,
    pub mixer_requests: u64,
    pub adsp_errors: u64,
    pub hci_commands: u64,
    pub hci_last_page_ms: u64,
    pub hci_page_interval_ms: u64,
    pub hci_events: u64,
    pub acl_tx: u64,
    pub acl_rx: u64,
    pub dsi_packets: u64,
    pub frame_submits: u64,
    pub frame_errors: u64,
    pub frames: u64,
    pub frame_address: u32,
    pub frame_stride: u32,
}

impl Diagnostics {
    // Keep the latest activity visible to borrow(). Errors, dropped samples, physical
    // inputs, display state and any future fields still participate in notification.
    pub(crate) fn refresh_counters(&mut self, new: &Self) {
        macro_rules! refresh {
        ($($field:ident),+ $(,)?) => { $(self.$field = new.$field;)+ };
    }
        refresh!(virtual_ms, mmio_reads, mmio_writes, same_address_reads);
        refresh!(last_mmio_pc, last_mmio_address, uart_bytes);
        refresh!(ap_ticks, tee_ticks, ap_irq_acks, tee_irq_acks);
        refresh!(adc_samples, pvt_samples, pvt_reads);
        refresh!(gnss_starts, gnss_queries, gnss_samples, gnss_rx_bytes);
        refresh!(vbus_edges, charger_reads, charger_writes);
        refresh!(battery_in_raw, battery_out_raw, key_edges, nfc_ready_edges);
        refresh!(sensor_ticks, sensor_notifications, sensor_irq_acks);
        refresh!(imu_reads, imu_writes, imu_samples, imu_fifo_bytes);
        refresh!(imu_config_frames, imu_range_reads);
        refresh!(gyro_samples, gyro_data_reads);
        refresh!(mag_reads, mag_writes, mag_samples, mag_consumed);
        refresh!(baro_reads, baro_writes, baro_samples);
        refresh!(light_samples, light_records);
        refresh!(haptic_ram_bytes, haptic_ram_reads);
        refresh!(haptic_effects, haptic_completed);
        refresh!(crown_reads, crown_events, crown_samples);
        refresh!(hash_finals, trng_fills, adsp_messages, mixer_requests);
        refresh!(hci_commands, hci_events, acl_tx, acl_rx);
        refresh!(dsi_packets, frame_submits, frames);
    }
}

pub(super) async fn probe(socket: &mut crate::qmp::Socket) -> anyhow::Result<crate::Probe> {
    use anyhow::Context;
    use serde_json::json;

    #[derive(serde::Deserialize)]
    struct Snapshot {
        panel_visible: bool,
        last_frame_ms: i64,
        #[serde(flatten)]
        diagnostics: Diagnostics,
    }

    let status = socket.execute("query-status", json!({})).await?;
    let raw = socket
        .execute(
            "qom-get",
            json!({"path":"/machine","property":"xring-status"}),
        )
        .await
        .context("读取 XRING 设备状态")?;
    let snapshot: Snapshot = serde_json::from_value(raw).context("XRING 设备状态格式无效")?;
    Ok(crate::Probe {
        qmp: status["status"]
            .as_str()
            .context("QMP 状态无效")?
            .to_owned(),
        panel_visible: snapshot.panel_visible,
        last_frame: (snapshot.last_frame_ms != 0)
            .then(|| crate::timestamp(snapshot.last_frame_ms))
            .transpose()?,
        bt_page_scan: socket
            .execute(
                "qom-get",
                json!({"path":"/machine/btss","property":"page-scan"}),
            )
            .await?
            .as_bool()
            .context("读取 XRING 蓝牙扫描状态")?,
        xring: Some(snapshot.diagnostics),
    })
}

/// The S4 welcome animation has a complete LVGL screen and pageview, but
/// its sole content is a frameanim object. Do not mistake it for a usable
/// page. The firmware can keep the animation attached behind later pages.
pub(super) fn starting_animation(nodes: &[crate::WidgetNode]) -> bool {
    nodes.iter().any(|n| n.kind == "frameanim")
        && nodes.iter().all(|n| {
            matches!(
                n.kind.as_str(),
                "object" | "eventdispatch" | "pageview" | "frameanim"
            )
        })
}
