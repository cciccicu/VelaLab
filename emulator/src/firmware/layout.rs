//! Software layouts of verified releases. Separate from board wiring and download URLs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BootGate {
    /// The UI is up by the time the radio is available.
    Scan,
    /// The radio starts while a static logo is visible.
    NextFrame,
    /// A burst of animation frames continues after the radio becomes available.
    AnimationEnd,
    /// Linux TCG can keep a static logo on screen through radio startup.
    ActivePage,
}

// The firmware can open the radio before OR after the dial's last transfer.
// Preserve the native Windows timing rules and avoid requiring a Windows
// disk-backed RAM snapshot as part of startup.
const fn panel_gate(native: BootGate) -> BootGate {
    if cfg!(target_os = "linux") {
        BootGate::ActivePage
    } else {
        native
    }
}

/// LVGL layout of the tested AP build. This can change independently of
/// board wiring, panel geometry and the AstroBox resource family.
#[derive(Debug, Clone, Copy)]
pub(crate) enum WidgetAbi {
    V8 {
        names: bool,
        wire_width: bool,
    },
    /// Offset in lv_obj_spec_attr_t, lv_spangroup_t size, lv_span_t stride.
    V9 {
        attr_count: u32,
        span_size: u32,
        span_entry: u32,
    },
}

#[derive(Debug)]
pub(crate) struct Layout {
    pub widgets: WidgetAbi,
    pub quick_app_config: &'static str,
    pub required_images: &'static [&'static str],
    pub boot_gate: BootGate,
    pub splash_crc: &'static [u32],
}

pub(super) const N62: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 44,
        span_size: 84,
        span_entry: 24,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh"],
    boot_gate: panel_gate(BootGate::NextFrame),
    splash_crc: &[],
};

pub(super) const N62W: Layout = Layout {
    widgets: WidgetAbi::V8 {
        names: false,
        wire_width: true,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh"],
    boot_gate: panel_gate(BootGate::NextFrame),
    splash_crc: &[],
};

pub(super) const N66: Layout = Layout {
    widgets: WidgetAbi::V8 {
        names: false,
        wire_width: false,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
    boot_gate: panel_gate(BootGate::AnimationEnd),
    splash_crc: &[0x0cfa_5b2d],
};

pub(super) const N67: Layout = Layout {
    widgets: WidgetAbi::V8 {
        names: true,
        wire_width: false,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
    boot_gate: panel_gate(BootGate::NextFrame),
    splash_crc: &[0xf8f3_a093, 0xdd61_bd19, 0xcd47_87be],
};

pub(super) const N67GL: Layout = Layout {
    widgets: WidgetAbi::V8 {
        names: false,
        wire_width: false,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
    boot_gate: panel_gate(BootGate::NextFrame),
    splash_crc: &[0xf8f3_a093, 0xdd61_bd19, 0xcd47_87be],
};

pub(super) const O62: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 44,
        span_size: 84,
        span_entry: 24,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin"],
    boot_gate: panel_gate(BootGate::NextFrame),
    splash_crc: &[],
};

pub(super) const O62M: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 44,
        span_size: 84,
        span_entry: 24,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
    boot_gate: BootGate::ActivePage,
    splash_crc: &[0xcc26_bcdb],
};

pub(super) const O65: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 44,
        span_size: 84,
        span_entry: 24,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
    boot_gate: BootGate::Scan,
    splash_crc: &[],
};

pub(super) const O65M: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 44,
        span_size: 84,
        span_entry: 24,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
    boot_gate: BootGate::ActivePage,
    splash_crc: &[0x2102_37f9],
};

pub(super) const O66: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 44,
        span_size: 84,
        span_entry: 24,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
    boot_gate: panel_gate(BootGate::AnimationEnd),
    splash_crc: &[0xdff1_f0a7],
};

pub(super) const P62: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 52,
        span_size: 104,
        span_entry: 36,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin"],
    boot_gate: panel_gate(BootGate::NextFrame),
    splash_crc: &[],
};

pub(super) const P65: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 44,
        span_size: 84,
        span_entry: 24,
    },
    quick_app_config: "quickappconfig.json",
    required_images: &["ota.sh", "vela_ota.bin", "vela_audio.bin"],
    boot_gate: BootGate::Scan,
    splash_crc: &[],
};

pub(super) const P67: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 48,
        span_size: 100,
        span_entry: 36,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin", "vela_bl2.bin"],
    boot_gate: panel_gate(BootGate::Scan),
    splash_crc: &[0xf8f3_a093, 0xdd61_bd19, 0xcd47_87be],
};

pub(super) const Q63: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 52,
        span_size: 104,
        span_entry: 40,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin"],
    boot_gate: panel_gate(BootGate::NextFrame),
    splash_crc: &[0x4541_74d4],
};

pub(super) const Q66: Layout = Layout {
    widgets: WidgetAbi::V9 {
        attr_count: 48,
        span_size: 100,
        span_entry: 36,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin"],
    boot_gate: panel_gate(BootGate::Scan),
    splash_crc: &[0xdff1_f0a7],
};
