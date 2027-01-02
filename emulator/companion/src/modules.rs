// SPDX-License-Identifier: AGPL-3.0-only
//! All transfers and management go through AstroBox's authenticated CPC2 path.
use crate::{Operation, receipt::Progress};
use anyhow::{Context, Result, bail, ensure};
use corelib::device::canopus::{self, CanopusCommand, CanopusDeviceModule, CanopusResult};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf, sync::Arc};

/// CQD1 reports the running Supervisor, not the module ABI or the SDK
/// target pack revision. Keep those independent even when numbers coincide.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct CanopusInfo {
    pub target_id: Option<String>,
    pub framework_revision: u32,
    pub safe_mode: bool,
    pub safe_mode_reason: u32,
    pub error_code: i32,
    pub module_count: u32,
    pub flags: u32,
    /// CQD1 +32: b12b70d writes scan_summary, e311190 and cc4eb43 write
    /// locale. Neither the CQD1 size nor framework_revision disambiguates it.
    pub locale_or_scan_summary: u32,
    pub request_slots: Option<u32>,
    pub host_window: Option<u32>,
    pub max_l2_payload: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct Module {
    pub id: String,
    pub slot: u32,
    pub version: u32,
    pub state: u32,
    pub state_name: String,
    pub enabled: Option<bool>,
    pub lifecycle_class: u32,
    pub flags: u32,
    /// The other slot may contain a cancelled, newer update.
    pub has_alternate: bool,
    pub update_pending: bool,
    pub activation_error: i32,
}

impl From<&CanopusDeviceModule> for Module {
    fn from(m: &CanopusDeviceModule) -> Self {
        Self {
            id: m.module_id.clone(),
            slot: m.slot,
            version: m.version,
            state: m.state,
            state_name: state_name(m.state).to_owned(),
            enabled: enabled(m.state),
            lifecycle_class: m.lifecycle_class,
            flags: m.flags,
            has_alternate: m.flags & 1 != 0,
            update_pending: m.flags & UPDATE_PENDING != 0,
            activation_error: m.activation_error as i32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleAck {
    Accepted,
    Queued,
    Running,
    Completed,
    RebootRequired,
}

impl ModuleAck {
    pub fn reboot_required(self) -> Option<bool> {
        match self {
            Self::Completed => Some(false),
            Self::RebootRequired => Some(true),
            Self::Accepted | Self::Queued | Self::Running => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deployment {
    pub id: String,
    pub result: ModuleAck,
    pub confirmed: bool,
    pub reboot_required: Option<bool>,
    /// Absent for a non-terminal ACK, or an empty slot after removal.
    pub observed: Option<Module>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
}

// Canopus e311190, sdk/c/canopus_runtime.h and manager/service/canopus_supervisor.h.
// CQM1 +24 is generation flags, NOT an enable bit. In particular 14 is a
// next-boot disable and 20 a pending removal: neither proves the final state.
const INSTALLED: u32 = 3;
const DISABLED: u32 = 4;
const ENABLED: u32 = 5;
const READY: u32 = 8;
const ACTIVE: u32 = 9;
const BOOT_RESIDENT: u32 = 13;
const UPDATE_PENDING: u32 = 1 << 1;

fn state_name(state: u32) -> &'static str {
    match state {
        1 => "discovered",
        2 => "verified",
        INSTALLED => "installed",
        DISABLED => "disabled",
        ENABLED => "enabled",
        6 => "loading",
        7 => "preparing",
        READY => "ready",
        ACTIVE => "active",
        10 => "stopping",
        11 => "draining",
        12 => "unloaded",
        BOOT_RESIDENT => "boot_resident",
        14 => "disabled_next_boot",
        15 => "failed",
        16 => "fail_stop",
        17 => "quarantined_next_boot",
        18 => "update_staged",
        19 => "reboot_required",
        20 => "remove_pending",
        _ => "unknown",
    }
}

fn enabled(state: u32) -> Option<bool> {
    match state {
        DISABLED => Some(false),
        ENABLED | READY | ACTIVE | BOOT_RESIDENT => Some(true),
        _ => None,
    }
}

pub(super) async fn info(addr: &str) -> Result<CanopusInfo> {
    let data = canopus::get_device_info(addr)
        .await
        .map_err(anyhow::Error::msg)
        .context("CPC2 未确认 Canopus Supervisor，请检查连接与设备上管理器的运行状态，重启后可能需要重新打开管理器")?;
    ensure!(
        data.module_count <= 16,
        "CQD1 报告的模块数量 {} 超出 16 个槽位",
        data.module_count
    );
    let target_id = data.target_id.filter(|id| !id.trim().is_empty());
    if let Some(id) = &target_id {
        validate_target(id)?;
    }
    Ok(CanopusInfo {
        target_id,
        module_count: data.module_count,
        safe_mode_reason: data.safe_mode_reason,
        error_code: data.error_code as i32,
        flags: data.flags,
        locale_or_scan_summary: data.scan_summary,
        request_slots: data.request_slots,
        host_window: data.host_window,
        max_l2_payload: data.max_l2_payload,
        framework_revision: data.framework_revision,
        safe_mode: data.safe_mode,
    })
}

pub(super) async fn list(addr: &str) -> Result<Vec<Module>> {
    let rows = canopus::list_device_modules(addr)
        .await
        .map_err(anyhow::Error::msg)
        .context("Canopus 模块列表读取失败")?;
    let mut ids = HashSet::new();
    ensure!(
        rows.iter().all(|m| ids.insert(&m.module_id)),
        "Supervisor 返回重复的模块 ID"
    );
    Ok(rows.iter().map(Module::from).collect())
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Change {
    Enable(bool),
    Activate,
    Rollback { cancel_pending: bool },
    Remove,
}

impl Operation {
    fn module_change(&self) -> Option<(&str, Change)> {
        match self {
            Self::SetModuleEnabled { id, enabled } => Some((id, Change::Enable(*enabled))),
            Self::ActivateModule { id } => Some((id, Change::Activate)),
            Self::RollbackModule { id, cancel_pending } => Some((
                id,
                Change::Rollback {
                    cancel_pending: *cancel_pending,
                },
            )),
            Self::RemoveModule { id } => Some((id, Change::Remove)),
            _ => None,
        }
    }

    pub fn changes_module(&self) -> bool {
        matches!(self, Self::InstallModule { .. }) || self.module_change().is_some()
    }
}

impl Change {
    fn label(self) -> &'static str {
        match self {
            Self::Enable(true) => "启用",
            Self::Enable(false) => "停用",
            Self::Activate => "激活",
            Self::Rollback {
                cancel_pending: false,
            } => "切换模块版本",
            Self::Rollback {
                cancel_pending: true,
            } => "取消版本切换",
            Self::Remove => "移除",
        }
    }
}

fn observed(action: Change, record: Option<&Module>, reboot_required: bool) -> bool {
    match action {
        Change::Remove => record.is_none(),
        // A generation switch only happens at a later load. Cancelling a
        // pending switch takes effect immediately on a Completed reply.
        Change::Rollback { cancel_pending } => {
            cancel_pending
                && !reboot_required
                && record.is_some_and(|m| m.flags & UPDATE_PENDING == 0)
        }
        Change::Enable(value) => record.is_some_and(|m| enabled(m.state) == Some(value)),
        // A still-resident copy is not proof that a requested reload has
        // happened when the Supervisor explicitly defers it until reboot.
        Change::Activate => record.is_some_and(|m| {
            !reboot_required
                && matches!(m.state, ACTIVE | BOOT_RESIDENT)
                && m.activation_error == 0
                && m.flags & UPDATE_PENDING == 0
        }),
    }
}

fn observed_install(version: u32, record: Option<&Module>) -> bool {
    record.is_some_and(|m| {
        m.version == version
            && m.flags & UPDATE_PENDING == 0
            && matches!(
                m.state,
                INSTALLED | DISABLED | ENABLED | READY | ACTIVE | BOOT_RESIDENT
            )
    })
}

impl Deployment {
    /// A batch has already inspected the immutable copy sent to each worker.
    /// Compare the requested generation, since the old one can still be live.
    pub fn validate_package(&self, package: &artifacts::NativeManifest) -> Result<()> {
        ensure!(
            self.id == package.module_id
                && self.requested_version.is_some()
                && self.requested_version == package.version_code
                && self
                    .target_id
                    .as_ref()
                    .is_some_and(|target| package.artifacts.iter().any(|a| &a.target_id == target)),
            "模块安装回执与待部署包不符，期望 {} 版本码 {:?}，收到 {} 版本码 {:?}，目标 {:?}",
            package.module_id,
            package.version_code,
            self.id,
            self.requested_version,
            self.target_id
        );
        Ok(())
    }

    /// Check the worker response against the original operation. A queued
    /// response, a stale slot, or an acknowledgement for a different command
    /// must never be turned into a positive result by another client.
    pub fn validate(&self, op: &Operation) -> Result<()> {
        let id = &self.id;
        ensure!(
            artifacts::valid_module_id(id),
            "Canopus 操作回执中的模块 ID 不符"
        );
        let action = if matches!(op, Operation::InstallModule { .. }) {
            None
        } else {
            let (expected, change) = op.module_change().context("Canopus 操作响应类型无效")?;
            ensure!(expected == id, "Canopus 操作回执中的模块 ID 不符");
            Some(change)
        };
        let row = self.observed.as_ref();
        ensure!(
            self.reboot_required == self.result.reboot_required()
                && (self.reboot_required.is_some() || (!self.confirmed && row.is_none()))
                && row.is_none_or(|m| m.id == *id
                    && m.slot < 16
                    && m.state != 0
                    && m.state_name == state_name(m.state)
                    && m.enabled == enabled(m.state)
                    && m.has_alternate == (m.flags & 1 != 0)
                    && m.update_pending == (m.flags & UPDATE_PENDING != 0)),
            "Canopus 模块 {id} 的 CPC2 回执与回读信息不一致"
        );
        let reboot = self.reboot_required == Some(true);
        let matched = match (action, &self.target_id, self.requested_version) {
            (Some(change), None, None) => observed(change, row, reboot),
            (None, Some(target), Some(version)) => {
                validate_target(target)?;
                ensure!(version != 0, "模块安装回执的版本码为零");
                !reboot && observed_install(version, row)
            }
            _ => bail!("Canopus 模块 {id} 的安装回执缺失或操作不符"),
        };
        ensure!(
            !self.confirmed || matched,
            "Canopus 模块 {id} 回读状态不能确认请求的操作"
        );
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleError {
    Rejected,
    Disallowed,
    Failed,
}

/// A negative reply is known even if a later diagnostic query fails.
/// CQD1 reports the *last* Supervisor error, not a per-command error field.
#[derive(Debug, Serialize, Deserialize)]
pub struct ModuleFailure {
    pub id: String,
    pub result: ModuleError,
    pub supervisor: Option<CanopusInfo>,
    pub observed: Option<Module>,
}

impl ModuleFailure {
    pub(crate) async fn diagnose(&mut self, addr: &str) {
        self.supervisor = info(addr).await.ok();
        if self.result == ModuleError::Failed
            && let Some(device) = &self.supervisor
            && device.module_count != 0
            && let Ok(rows) = list(addr).await
        {
            self.observed = rows.into_iter().find(|m| m.id == self.id);
        }
    }
}

impl std::fmt::Display for ModuleFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Supervisor 对模块 {} 返回 {:?}", self.id, self.result)?;
        if let Some(info) = &self.supervisor {
            if info.error_code != 0 {
                write!(
                    f,
                    "，最近错误码 {}（{}）",
                    info.error_code,
                    diagnostic(info.error_code)
                )?;
            }
            write!(
                f,
                "，目标 {}，安全模式 {}",
                info.target_id.as_deref().unwrap_or("未知"),
                info.safe_mode
            )?;
        }
        if let Some(row) = &self.observed {
            write!(
                f,
                "，模块状态 {}，activation_error={}",
                row.state_name, row.activation_error
            )?;
        }
        Ok(())
    }
}

impl std::error::Error for ModuleFailure {}

fn command_result(result: CanopusResult) -> Result<ModuleAck, ModuleError> {
    match result {
        CanopusResult::Completed => Ok(ModuleAck::Completed),
        CanopusResult::RebootRequired => Ok(ModuleAck::RebootRequired),
        CanopusResult::Accepted => Ok(ModuleAck::Accepted),
        CanopusResult::Queued => Ok(ModuleAck::Queued),
        CanopusResult::Running => Ok(ModuleAck::Running),
        CanopusResult::Rejected => Err(ModuleError::Rejected),
        CanopusResult::Disallowed => Err(ModuleError::Disallowed),
        CanopusResult::Failed => Err(ModuleError::Failed),
    }
}

// SCAN is a mutating inbox command on older Supervisors. Newer builds
// reserve its opcode and may return a negative ACK. There is no module ID,
// and neither the module list nor CQD1's locale word proves a scan occurred.
pub(super) async fn scan(addr: &str) -> Result<Result<ModuleAck, ModuleError>> {
    let reply = canopus::trigger_scan(addr)
        .await
        .map_err(anyhow::Error::msg)
        .context("未取得 Canopus 收件箱扫描回执")?;
    Ok(command_result(reply.result))
}

fn acknowledgement(id: String, result: CanopusResult) -> Result<Deployment> {
    let result = command_result(result).map_err(|result| ModuleFailure {
        id: id.clone(),
        result,
        supervisor: None,
        observed: None,
    })?;
    Ok(Deployment {
        id,
        result,
        confirmed: false,
        reboot_required: result.reboot_required(),
        observed: None,
        requested_version: None,
        target_id: None,
    })
}

async fn verify(
    addr: &str,
    mut receipt: Deployment,
    progress: &mut Progress,
    matches: impl FnOnce(Option<&Module>, bool) -> bool,
) -> Result<Deployment> {
    // A queued request must not be confirmed by an older, coincidentally
    // matching row. Only terminal acknowledgements enter readback.
    if let Some(reboot) = receipt.reboot_required {
        progress.accepted(&receipt.id, receipt.reboot_required);
        let rows = list(addr).await.context("无法读回，请重新查询模块列表")?;
        let row = rows.into_iter().find(|m| m.id == receipt.id);
        receipt.confirmed = matches(row.as_ref(), reboot);
        receipt.observed = row;
    }
    // The CLI/MCP client can lose its channel after handing the command to
    // this worker. Preserve the result separately from transfer progress.
    log::info!(target: "emubt", "CPC2 {} {:?} confirmed={} readback(version,state,flags)={:?}",
        receipt.id, receipt.result, receipt.confirmed,
        receipt.observed.as_ref().map(|m| (m.version, m.state, m.flags)));
    Ok(receipt)
}

// Stable diagnostics in manager/service/canopus_supervisor.h. CQD1 is
// a snapshot of the last error, not a substitute for the command result.
fn diagnostic(code: i32) -> &'static str {
    match code {
        -3 => "模块槽位已满",
        -4 => "槽位或状态不允许此操作，激活前请检查模块是否已安装并启用",
        -5 => "暂存失败",
        -6 => "加载失败",
        -7 => "卸载失败",
        -9 => "模块仍有未释放的引用或资源",
        -10 => "安全模式限制",
        -17..=-11 => "模块注册表读写或校验失败",
        -19..=-18 => "模块描述符缺失或无效",
        -20 => "激活失败，请检查模块列表中的 activation_error",
        -21 => "可用内存不足",
        -22 => "新版本失败，已选回前一版本",
        -23 => "没有可切换的另一代模块",
        -24 => "待切换版本验证失败",
        -25 => "连续启动不稳定，模块已禁用",
        -26 => "注册启动入口失败",
        -103..=-102 | -108..=-107 => "无法读取或验证安装收据",
        -104 => "模块文件验证失败",
        -105 => "与已安装或待切换的模块版本码重复，请提升 version_code 后重新构建",
        -109 => "设备拒绝降级，请检查已安装版本",
        -110 => "移动暂存文件失败",
        -111 => "包中没有匹配此固件的产物",
        _ => "请检查 Supervisor 状态与设备日志",
    }
}

pub(super) async fn change(
    addr: &str,
    id: String,
    change: Change,
    progress: &mut Progress,
) -> Result<Deployment> {
    ensure!(
        artifacts::valid_module_id(&id),
        "Canopus 模块 ID 无效 {id:?}"
    );
    // sup_plan_rollback toggles pending_switch on each request. Check
    // intent while holding the worker radio lock, including repeated calls.
    let prior_version = if let Change::Rollback { cancel_pending } = change {
        let rows = list(addr).await?;
        let current = rows
            .iter()
            .find(|m| m.id == id)
            .with_context(|| format!("无法切换，设备上没有模块 {id}"))?;
        validate_rollback(current, cancel_pending)?;
        Some(current.version)
    } else {
        None
    };
    let response = match change {
        Change::Enable(value) => canopus::set_module_enabled(addr, &id, value).await,
        Change::Activate | Change::Rollback { .. } => {
            // Core's high-level activation helper collapses Accepted, Queued
            // and Running into an error. Its public CPC2 request API preserves
            // the actual result. Module IDs on the wire are NUL-terminated.
            let mut payload = id.as_bytes().to_vec();
            payload.push(0);
            canopus::request(
                addr,
                if matches!(change, Change::Activate) {
                    CanopusCommand::Activate
                } else {
                    CanopusCommand::Rollback
                },
                payload,
                std::time::Duration::from_secs(30),
            )
            .await
        }
        Change::Remove => canopus::remove_module_cpc2(addr, &id).await,
    }
    .map_err(anyhow::Error::msg)
    .with_context(|| {
        format!(
            "{}模块 {id} 未获回执，执行结果未知，请重新查询模块列表",
            change.label()
        )
    })?;
    let receipt = acknowledgement(id, response.result)?;
    verify(addr, receipt, progress, |m, reboot| {
        observed(change, m, reboot)
            && prior_version.is_none_or(|v| m.is_some_and(|row| row.version == v))
    })
    .await
}

fn validate_rollback(row: &Module, cancel_pending: bool) -> Result<()> {
    let pending = row.flags & UPDATE_PENDING != 0;
    ensure!(
        !pending || cancel_pending,
        "模块 {} 有待生效的版本切换，需先取消切换",
        row.id
    );
    ensure!(
        pending || !cancel_pending,
        "模块 {} 没有待取消的切换",
        row.id
    );
    Ok(())
}

fn validate_target(id: &str) -> Result<()> {
    ensure!(
        !id.is_empty()
            && id.len() < 48
            && !id.starts_with('.')
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
        "CQD1 报告了无效的 target_id {id:?}"
    );
    Ok(())
}

fn installation_target(supervisor: CanopusInfo) -> Result<String> {
    // sup_safe_mode_allows permits only payload-free first-party recovery
    // steps. Staging a native package may still work, even though Install
    // will then be disallowed. Do not leave that transfer on the device.
    ensure!(
        !supervisor.safe_mode,
        "Canopus Supervisor 处于安全模式（原因 {}），不允许安装原生模块，未传输模块",
        supervisor.safe_mode_reason
    );
    supervisor
        .target_id
        .filter(|id| !id.trim().is_empty())
        .context("Supervisor 未报告精确 target_id，不支持原生安装，未传输模块")
}

pub(super) async fn install(
    addr: &str,
    path: PathBuf,
    progress: &mut Progress,
) -> Result<Deployment> {
    let target = installation_target(info(addr).await?)?;
    let (data, id, version, target) = tokio::task::spawn_blocking(move || {
        let data = artifacts::read_file(&path)?;
        let (id, version) = artifacts::prepare_native(&data, &target)
            .with_context(|| format!("无法为目标 {target} 准备模块"))?;
        Ok::<_, anyhow::Error>((data, id, version, target))
    })
    .await??;
    // The core rechecks the target on the live device, stages receipts, ELF
    // and resources with per-chunk acknowledgements and aborts on stage errors.
    let started = std::time::Instant::now();
    let label = format!("{id} [{target}]");
    log::info!(target: "emubt", "CPC2 {label} 开始安装，包大小 {} 字节", data.len());
    let percent = std::sync::atomic::AtomicU8::new(0);
    let transfer = crate::transfer_reporter();
    let report = Arc::new(move |fraction: f32, _| {
        transfer(fraction);
        let step = (fraction * 20.0) as u8;
        if step > percent.fetch_max(step, std::sync::atomic::Ordering::Relaxed) {
            log::info!(target: "emubt", "CPC2 {label} 传输与提交 {}%，经过 {} 秒", step * 5, started.elapsed().as_secs());
        }
    });
    let response = canopus::install_native_package(addr, &data, &target, report)
        .await
        .map_err(anyhow::Error::msg)
        .with_context(|| {
            format!("模块 {id} 目标 {target} 的 CPC2 传输或安装未完成，请重新查询模块列表")
        })?;
    let mut receipt = acknowledgement(id, response.result)?;
    receipt.target_id = Some(target);
    receipt.requested_version = Some(version);
    verify(addr, receipt, progress, |m, reboot| {
        !reboot && observed_install(version, m)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(state: u32) -> CanopusDeviceModule {
        CanopusDeviceModule {
            slot: 1,
            module_id: "demo".into(),
            version: 7,
            state,
            lifecycle_class: 0,
            flags: 0,
            activation_error: 0,
        }
    }

    fn row(state: u32) -> Module {
        Module::from(&raw(state))
    }

    #[test]
    fn safe_mode_or_missing_identity_stops_native_install_before_staging() {
        let device = |safe_mode, target: Option<&str>| CanopusInfo {
            target_id: target.map(str::to_owned),
            framework_revision: 1,
            safe_mode,
            module_count: 0,
            safe_mode_reason: 0,
            error_code: 0,
            flags: 0,
            locale_or_scan_summary: 0,
            request_slots: None,
            host_window: None,
            max_l2_payload: None,
        };
        let id = "xiaomi-band-11-4.100.155";
        let denied = installation_target(device(true, Some(id))).unwrap_err();
        assert!(denied.to_string().contains("安全模式"));
        for missing in [None, Some(""), Some("  ")] {
            assert!(installation_target(device(false, missing)).is_err());
        }
        assert_eq!(installation_target(device(false, Some(id))).unwrap(), id);
    }

    #[test]
    fn next_boot_and_unknown_states_are_not_final() {
        for state in [0, 3, 14, 15, 18, 19, 20, 255] {
            assert_eq!(enabled(state), None);
            assert!(!observed(Change::Enable(false), Some(&row(state)), true));
            assert!(!observed(Change::Activate, Some(&row(state)), false));
        }
        assert!(observed(Change::Enable(false), Some(&row(4)), true));
        assert!(observed(Change::Enable(true), Some(&row(5)), true));
        assert!(!observed(Change::Remove, Some(&row(20)), true));
        assert!(observed(Change::Remove, None, true));
    }

    #[test]
    fn generation_flags_are_not_enable_flags() {
        let mut m = row(9);
        assert!(observed_install(7, Some(&m)));
        assert!(!observed_install(8, Some(&m)));
        assert!(observed(Change::Activate, Some(&m), false));
        assert!(!observed(Change::Activate, Some(&m), true));
        m.activation_error = 55;
        assert!(!observed(Change::Activate, Some(&m), false));
        m.flags = UPDATE_PENDING;
        assert!(!observed_install(7, Some(&m)));
        m.activation_error = 0;
        assert!(!observed(Change::Activate, Some(&m), false));
        assert!(observed(Change::Activate, Some(&row(13)), false));
    }

    #[test]
    fn rollback_is_guarded_and_preserves_unrecognized_flags() {
        let mut m = row(ACTIVE);
        m.flags = 0x4000_0001;
        assert!(validate_rollback(&m, false).is_ok());
        assert!(validate_rollback(&m, true).is_err());
        let cancel = Change::Rollback {
            cancel_pending: true,
        };
        assert!(observed(cancel, Some(&m), false));
        assert!(!observed(cancel, Some(&m), true));
        m.flags |= UPDATE_PENDING;
        assert!(validate_rollback(&m, false).is_err());
        assert!(validate_rollback(&m, true).is_ok());
        assert!(!observed(cancel, Some(&m), false));
        let mut m = raw(ACTIVE);
        m.flags = 0x4000_0003;
        let info = Module::from(&m);
        assert!(info.update_pending && info.has_alternate);
        assert_eq!(info.flags, m.flags);
        m.activation_error = (-20_i32) as u32;
        m.state = 0xffff;
        let info = Module::from(&m);
        assert_eq!(info.activation_error, -20);
        assert_eq!(info.enabled, None);
        assert_eq!(info.state_name, "unknown");
    }

    #[test]
    fn cqd1_identity_is_a_fixed_ascii_name() {
        for id in [
            "",
            " ",
            ".",
            "../x",
            "带空格 x",
            "ab/12",
            r"a\b",
            "abc\x00",
            &"X".repeat(48),
        ] {
            assert!(validate_target(id).is_err(), "{id:?}");
        }
        assert!(validate_target("xiaomi-band-10-pro-3.101.043").is_ok());
    }

    #[test]
    fn batch_checks_the_requested_package_not_the_old_active_generation() {
        let manifest: artifacts::NativeManifest = serde_json::from_value(serde_json::json!({
            "module_id":"demo", "version_code":8, "lifecycle":"removable", "canopus_abi":"2",
            "artifacts":[{"target_id":"band-1.0","firmware_sha256":"a","path":"module.elf",
                  "sha256":"b","receipt_path":"demo.cmi","receipt_sha256":"c"}]
        }))
        .unwrap();
        let mut ack = acknowledgement("demo".into(), CanopusResult::RebootRequired).unwrap();
        ack.observed = Some(row(ACTIVE));
        ack.target_id = Some("band-1.0".into());
        ack.requested_version = Some(8);
        ack.validate_package(&manifest).unwrap();
        ack.requested_version = Some(7);
        assert!(ack.validate_package(&manifest).is_err());
        ack.requested_version = Some(8);
        ack.target_id = Some("band-1.1".into());
        assert!(ack.validate_package(&manifest).is_err());
        ack.target_id = Some("band-1.0".into());
        ack.id = "another".into();
        assert!(ack.validate_package(&manifest).is_err());
    }

    #[test]
    fn worker_receipt_cannot_confirm_another_operation_or_stale_generation() {
        let op = Operation::InstallModule {
            package: "demo.canopus".into(),
        };
        let activate = Operation::ActivateModule { id: "demo".into() };
        let mut ack = acknowledgement("demo".into(), CanopusResult::Completed).unwrap();
        assert!(ack.validate(&op).is_err());
        ack.observed = Some(row(ACTIVE));
        ack.confirmed = true;
        ack.validate(&activate).unwrap();
        ack.requested_version = Some(7);
        ack.target_id = Some("band-1.0".into());
        assert!(ack.validate(&activate).is_err());
        ack.validate(&op).unwrap();
        ack.requested_version = Some(8);
        assert!(ack.validate(&op).is_err());
        ack.requested_version = Some(7);
        ack.observed.as_mut().unwrap().flags |= UPDATE_PENDING;
        assert!(ack.validate(&op).is_err());
        ack.observed.as_mut().unwrap().update_pending = true;
        assert!(ack.validate(&op).is_err());
        ack.confirmed = false;
        ack.requested_version = Some(0);
        assert!(ack.validate(&op).is_err());
        ack.requested_version = Some(7);
        ack.validate(&op).unwrap();
        ack.result = ModuleAck::Running;
        ack.reboot_required = None;
        assert!(ack.validate(&op).is_err());
    }

    #[test]
    fn supervisor_outcomes_preserve_uncertainty() {
        use CanopusResult::*;
        for (result, reboot) in [
            (Completed, Some(false)),
            (RebootRequired, Some(true)),
            (Accepted, None),
            (Queued, None),
            (Running, None),
        ] {
            let r = acknowledgement("demo".into(), result).unwrap();
            assert!(!r.confirmed);
            assert_eq!(r.reboot_required, reboot);
        }
        for result in [Failed, Rejected, Disallowed] {
            let error = acknowledgement("demo".into(), result).unwrap_err();
            let failed = error.downcast_ref::<ModuleFailure>().unwrap();
            let json = serde_json::to_value(failed).unwrap();
            assert_eq!(json["result"], format!("{result:?}").to_lowercase());
            assert!(json["supervisor"].is_null() && json["observed"].is_null());
        }
    }

    #[tokio::test]
    async fn nonterminal_ack_does_not_confirm_a_preexisting_row() {
        use CanopusResult::*;
        for result in [Accepted, Queued, Running] {
            let mut progress = Progress::default();
            let receipt = acknowledgement("demo".into(), result).unwrap();
            let response = verify("unused", receipt, &mut progress, |_, _| {
                panic!("premature readback")
            })
            .await
            .unwrap();
            assert!(!response.confirmed && response.reboot_required.is_none());
        }
    }
}
