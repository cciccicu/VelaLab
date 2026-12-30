//! EasyFace editor IDs, alternative layouts and target inference for FPRJ imports.
use super::{
    PROFILES, Profile, REDMI6, Renderer, S5, Selection, Target, TargetCapabilities, renderer,
    target_capabilities,
};
use anyhow::{Context, Result, ensure};

// An editor number is not always a firmware identifier. A second layout
// requires an explicit --target and, if the artwork size changes, v:canvas.
// Never infer the layout from the preview or the presence of a Lua entry.
pub(super) static DECLARED_LAYOUTS: &[Profile] = &[
    Profile {
        targets: &["xmws541"],
        canvas: (466, 466),
        ..S5
    },
    Profile {
        // Existing Watch 6 calendar projects use the Watch 5 editor.
        device_type: 465,
        ..REDMI6
    },
];

pub fn profile(device_type: u32) -> Result<&'static Profile> {
    PROFILES
        .iter()
        .find(|p| p.device_type == device_type)
        .with_context(|| {
            format!("尚不支持 DeviceType={device_type}，请用 targets 查看当前小米资源目标")
        })
}

/// Validate a conventional project without an explicit canvas.
pub fn validate_target(device_type: u32, target: &Target) -> Result<()> {
    project_profile(device_type, None, Some(target)).map(|_| ())
}

pub(crate) fn select(
    device_type: u32,
    canvas: Option<(u16, u16)>,
    target: Option<&Target>,
) -> Result<Selection> {
    Ok(Selection {
        profile: project_profile(device_type, canvas, target)?,
        target: target.map(|t| t.id),
        firmware: None,
    })
}

fn project_profile(
    device_type: u32,
    canvas: Option<(u16, u16)>,
    target: Option<&Target>,
) -> Result<&'static Profile> {
    let source = profile(device_type)?;
    let Some(t) = target else {
        ensure!(
            canvas.is_none_or(|size| size == source.canvas),
            "DeviceType={device_type} 默认画布为 {}x{}，其他 v:canvas 请核对尺寸并明确指定 --target",
            source.canvas.0,
            source.canvas.1
        );
        return Ok(source);
    };
    target_layout(source, canvas, &target_capabilities(t)?)
}

pub(crate) fn target_layout(
    source: &'static Profile,
    canvas: Option<(u16, u16)>,
    caps: &TargetCapabilities,
) -> Result<&'static Profile> {
    let device_type = source.device_type;
    if let Some(layout) = caps
        .declared_layouts
        .iter()
        .find(|p| p.device_type == device_type)
    {
        ensure!(
            canvas.unwrap_or(source.canvas) == layout.canvas,
            "目标 {} 需要 {}×{} 的布局。DeviceType={device_type} 默认为 {}×{}，只有已按小屏排版的工程才能显式声明 v:canvas=\"{}x{}\"。不会自动缩放",
            caps.id,
            layout.canvas.0,
            layout.canvas.1,
            source.canvas.0,
            source.canvas.1,
            layout.canvas.0,
            layout.canvas.1
        );
        return Ok(layout);
    }
    let expected = caps.profile;
    ensure!(
        device_type == expected.device_type && canvas.is_none_or(|size| size == expected.canvas),
        "目标 {} ({}) 需要 DeviceType={}、画布 {}×{}，工程为 DeviceType={device_type}、画布 {}×{}",
        caps.id,
        caps.name,
        expected.device_type,
        expected.canvas.0,
        expected.canvas.1,
        canvas.unwrap_or(source.canvas).0,
        canvas.unwrap_or(source.canvas).1
    );
    Ok(expected)
}

// Without --target a project must work on each default model for its editor ID.
pub(super) fn require_for_profile(
    profile: &Profile,
    label: &str,
    supported: impl Fn(Renderer) -> bool,
) -> Result<()> {
    let mut eligible = Vec::new();
    for &id in profile.targets {
        if supported(renderer(id)?) {
            eligible.push(id);
        }
    }
    if eligible.is_empty() {
        for &id in DECLARED_LAYOUTS
            .iter()
            .filter(|p| p.device_type == profile.device_type && p.canvas == profile.canvas)
            .flat_map(|p| p.targets)
        {
            if supported(renderer(id)?) {
                anyhow::bail!(
                    "DeviceType={} 默认机型不支持{label}。若工程面向 {id}，请明确 --target {id}",
                    profile.device_type
                );
            }
        }
    }
    ensure!(
        !eligible.is_empty(),
        "DeviceType={} 暂不支持{label}",
        profile.device_type
    );
    ensure!(
        eligible.len() == profile.targets.len(),
        "DeviceType={} 各机型对{label}的支持不同，请明确 --target {}",
        profile.device_type,
        eligible.join(" 或 ")
    );
    Ok(())
}
