//! Software layouts of verified releases. Separate from board wiring and download URLs.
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

/// Some screen services derive their result from a hold count and a
/// preference. Newer services store the final hardware state separately.
#[derive(Debug, Clone, Copy)]
pub(crate) enum DisplayService {
    Held { mode: u32, enable: Option<u32> },
    Applied { state: u32 },
}

impl DisplayService {
    const CLASSIC: Self = Self::Held {
        mode: 0x1c4,
        enable: None,
    };
    const fn gated(enable: u32) -> Self {
        Self::Held {
            mode: 0x1dc,
            enable: Some(enable),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Layout {
    /// BES program relative to the resource or vendor volume.
    pub gnss_program: Option<&'static str>,
    pub display: DisplayService,
    pub widgets: WidgetAbi,
    pub quick_app_config: &'static str,
    pub required_images: &'static [&'static str],
}

// The two common layouts carry no board identity. Reuse one only when
// the volume requirements, screen service and LVGL ABI all agree.
pub(super) const CLASSIC_V8: Layout = Layout {
    gnss_program: None,
    display: DisplayService::CLASSIC,
    widgets: WidgetAbi::V8 {
        names: false,
        wire_width: false,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
};

pub(super) const CLASSIC_V9: Layout = Layout {
    gnss_program: None,
    display: DisplayService::CLASSIC,
    widgets: WidgetAbi::V9 {
        attr_count: 44,
        span_size: 84,
        span_entry: 24,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &[],
};

pub(super) const N62: Layout = Layout {
    gnss_program: Some("gps/gnss_CM4.bin"),
    required_images: &["ota.sh"],
    ..CLASSIC_V9
};

pub(super) const N62W: Layout = Layout {
    gnss_program: Some("gps/gnss_CM4.bin"),
    display: DisplayService::Held {
        mode: 0x1b4,
        enable: None,
    },
    widgets: WidgetAbi::V8 {
        names: false,
        wire_width: true,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh"],
};

pub(super) const N67: Layout = Layout {
    widgets: WidgetAbi::V8 {
        names: true,
        wire_width: false,
    },
    ..CLASSIC_V8
};

pub(super) const O62: Layout = Layout {
    gnss_program: Some("gps/gnss_CM4.bin"),
    required_images: &["ota.sh", "vela_ota.bin"],
    ..CLASSIC_V9
};

pub(super) const P62: Layout = Layout {
    gnss_program: None,
    display: DisplayService::gated(0x360),
    widgets: WidgetAbi::V9 {
        attr_count: 52,
        span_size: 104,
        span_entry: 36,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin"],
};

pub(super) const P62_3: Layout = Layout {
    display: DisplayService::CLASSIC,
    widgets: WidgetAbi::V9 {
        attr_count: 48,
        span_size: 100,
        span_entry: 36,
    },
    ..P62
};

pub(super) const P65: Layout = Layout {
    gnss_program: Some("vendor/gps/gnss_demo.bin"),
    quick_app_config: "quickappconfig.json",
    required_images: &["ota.sh", "vela_ota.bin", "vela_audio.bin"],
    ..CLASSIC_V9
};

pub(super) const P67: Layout = Layout {
    gnss_program: Some("gps/ag3335m_firmware/gnss_demo.bin"),
    display: DisplayService::CLASSIC,
    widgets: WidgetAbi::V9 {
        attr_count: 48,
        span_size: 100,
        span_entry: 36,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin", "vela_bl2.bin"],
};

pub(super) const Q63: Layout = Layout {
    gnss_program: Some("gps/gnss_CM4.bin"),
    display: DisplayService::gated(0x354),
    widgets: WidgetAbi::V9 {
        attr_count: 52,
        span_size: 104,
        span_entry: 40,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin"],
};

pub(super) const R66: Layout = Layout {
    gnss_program: None,
    display: DisplayService::gated(0x360),
    widgets: WidgetAbi::V9 {
        attr_count: 52,
        span_size: 104,
        span_entry: 36,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin"],
};

pub(super) const Q66: Layout = Layout {
    gnss_program: None,
    display: DisplayService::gated(0x34c),
    widgets: WidgetAbi::V9 {
        attr_count: 48,
        span_size: 100,
        span_entry: 36,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin"],
};

pub(super) const P67_4: Layout = Layout {
    gnss_program: Some("vendor/gnss/ag3335m_firmware/gnss_fw.bin"),
    display: DisplayService::Applied { state: 0x549 },
    widgets: WidgetAbi::V9 {
        attr_count: 52,
        span_size: 104,
        span_entry: 36,
    },
    ..P67
};

pub(super) const P67_4_NO_BL2: Layout = Layout {
    required_images: &["ota.sh", "vela_ota.bin"],
    ..P67_4
};

pub(super) const Q63GL: Layout = Layout {
    display: DisplayService::gated(0x3b4),
    ..Q63
};

pub(super) const Q65: Layout = Layout {
    gnss_program: None,
    display: DisplayService::Applied { state: 0x549 },
    widgets: WidgetAbi::V9 {
        attr_count: 52,
        span_size: 104,
        span_entry: 36,
    },
    quick_app_config: "app/quickapp/config.json",
    required_images: &["ota.sh", "vela_ota.bin", "vela_audio_img.bin"],
};

#[cfg(test)]
mod tests {
    #[test]
    fn every_gnss_program_matches_the_wired_receiver() {
        for model in crate::model::registered() {
            for firmware in model.versions {
                assert_eq!(
                    model.needs_gnss_image(),
                    firmware.layout.gnss_program.is_some(),
                    "{}@{}",
                    model.board,
                    firmware.version
                );
            }
        }
    }
}
