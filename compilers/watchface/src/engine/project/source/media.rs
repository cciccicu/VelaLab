//! Build-time decisions depend on the selected device and page, never on live data.
use crate::{
    ScreenShape,
    profiles::{PaletteMode, TargetCapabilities},
};
use anyhow::{Context, Result, bail, ensure};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) struct Scope<'a> {
    pub theme: Option<&'a str>,
    pub aod: bool,
    pub names: &'a HashSet<&'a str>,
}

#[derive(Default)]
pub(super) struct Match {
    pub active: bool,
    pub per_page: bool,
}

pub(super) fn evaluate(
    view: &TargetCapabilities,
    page: Option<Scope<'_>>,
    expr: &str,
) -> Result<Match> {
    let mut result = Match::default();
    // As in CSS, alternatives are comma-separated and each alternative
    // can combine several requirements. Validate the entire list.
    for mut query in expr.split(',') {
        let mut active = true;
        loop {
            let (body, rest) = query
                .trim_start()
                .strip_prefix('(')
                .and_then(|v| v.split_once(')'))
                .context("media 条件应写在括号内，如 (min-width: 300px)")?;
            let (key, value) = body.split_once(':').context("media 条件缺少冒号")?;
            let (key, value) = (key.trim(), value.trim());
            active &= if matches!(key, "theme" | "page") {
                result.per_page = true;
                page.context(
                    "theme 与 page 只能在子元素或 @media 中筛选，不能用于 screen 或 aod 的 media",
                )?
                .matches(key, value)?
            } else {
                clause(view, key, value)?
            };
            if rest.trim().is_empty() {
                break;
            }
            query = rest
                .trim_start()
                .strip_prefix("and")
                .context("多个 media 条件用 and 连接")?;
        }
        result.active |= active;
    }
    Ok(result)
}

impl Scope<'_> {
    fn matches(self, key: &str, value: &str) -> Result<bool> {
        if key == "theme" {
            ensure!(
                self.names.contains(value),
                "未声明的样式 {value:?}，请检查 screen 的 theme 或 themes"
            );
            return Ok(self.theme == Some(value));
        }
        match value {
            "screen" => Ok(!self.aod),
            "aod" => Ok(self.aod),
            _ => bail!("未知页面 {value:?}，请用 screen 或 aod"),
        }
    }
}

fn clause(view: &TargetCapabilities, key: &str, value: &str) -> Result<bool> {
    match key {
        "supports" | "lacks" => {
            // These are the boolean field names from `targets`. Unknown
            // names are errors, including in an inactive media block.
            let available = match value {
                "charging_visibility" => view.profile.charging_visibility,
                "system_arc_text" => view.profile.system_arc_text,
                "global_recolor" => view.global_recolor,
                "conditional_groups" => view.conditional_groups,
                "conditional_weather" => view.conditional_weather,
                "conditional_editing" => view.conditional_editing,
                "timezone_picker" => view.timezone_picker,
                "weather_icon" => view.weather_icon,
                "wrist_attitude" => view.wrist_attitude,
                "training_metrics" => view.training_metrics,
                "uv_exposure" => view.uv_exposure,
                "solar_hours_12" => view.solar_hours_12,
                "per_theme_aod" => view.per_theme_aod,
                "linked_options" => view.linked_options,
                "animation_clips" => view.animation_clips,
                "quick_app_shortcuts" => view.quick_app_shortcuts,
                "lua_entry" => view.lua_entry,
                "lua_shortcuts" => view.lua_shortcuts,
                "workout_shortcuts" => view.workout_shortcuts,
                "rotated_system_text" => view.rotated_system_text,
                "system_digits" => view.system_digits,
                "system_text_weights" => view.system_text_weights,
                "system_text_wrap" => view.system_text_wrap,
                "system_text_overflow" => view.system_text_overflow,
                "rive" => view.rive,
                _ => bail!("未知设备能力 {value:?}，请使用 targets 中的布尔字段"),
            };
            Ok(available == (key == "supports"))
        }
        "target" => {
            crate::resolve_target(value)?;
            Ok(view.id == value)
        }
        "app" | "lacks-app" => Ok(view.opens_app(value)? == (key == "app")),
        "workout" | "lacks-workout" => Ok(view.offers_workout(value)? == (key == "workout")),
        "source" | "lacks-source" => {
            Ok(view.accepts_source(super::fields::lookup(value)?)? == (key == "source"))
        }
        "palette" => {
            let mode = match value {
                "variants" => PaletteMode::Variants,
                "global" => PaletteMode::Global,
                "none" => PaletteMode::None,
                _ => bail!("未知配色模式 palette {value:?}，请用 variants、global 或 none"),
            };
            Ok(view.profile.palette_mode() == mode)
        }
        "min-branches" | "min-choices" | "min-positions" => {
            let limit = match key {
                "min-branches" => view.max_branches,
                "min-choices" => view.max_choices,
                _ => view.max_positions,
            };
            let needed = value
                .parse::<usize>()
                .with_context(|| format!("{key} 需要整数数量，如 32，收到 {value:?}"))?;
            Ok(needed <= limit)
        }
        "shape" => {
            let shape = match value {
                "pill" => ScreenShape::Pill,
                "rounded-rect" => ScreenShape::RoundedRect,
                "round" => ScreenShape::Round,
                _ => bail!("未知屏幕 shape {value:?}，请用 pill、rounded-rect 或 round"),
            };
            Ok(view.profile.shape == shape)
        }
        "width" | "height" | "min-width" | "max-width" | "min-height" | "max-height" => {
            let (width, height) = view.profile.canvas;
            let axis = if key.ends_with("width") {
                width
            } else {
                height
            };
            let pixels = value
                .strip_suffix("px")
                .and_then(|s| s.parse::<u32>().ok())
                .with_context(|| format!("{key} 需要整数像素，如 300px，收到 {value:?}"))?;
            let axis = u32::from(axis);
            Ok(if key.starts_with("min-") {
                axis >= pixels
            } else if key.starts_with("max-") {
                axis <= pixels
            } else {
                axis == pixels
            })
        }
        _ => bail!("未知 media 条件 {key:?}，构建时只能匹配设备、能力、屏幕、样式和页面"),
    }
}
