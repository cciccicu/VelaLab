use crate::{QuickAppNote, guest, install};
use serde::{Deserialize, Serialize};

/// A lifecycle failure that callers can handle without parsing diagnostics.
#[derive(Debug)]
pub enum InstanceError {
    InvalidName,
    NotFound,
    AlreadyExists,
    Replaced,
    NotRunning,
    Running(u32),
    QuickAppUnavailable(&'static str, &'static str, QuickAppNote),
}

impl std::fmt::Display for InstanceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidName => f.write_str(
                "实例标识需以英文字母或数字开头，只能含英文字母、数字、下划线和短横线，最长 48 字符",
            ),
            Self::NotFound => f.write_str("实例不存在"),
            Self::AlreadyExists => f.write_str("实例已存在"),
            Self::Replaced => f.write_str("同名实例已重建，请重新打开"),
            Self::NotRunning => f.write_str("实例未运行"),
            Self::Running(pid) => write!(f, "实例正在运行，PID {pid}"),
            Self::QuickAppUnavailable(board, version, note) => write!(f, "{board}@{version} {note}"),
        }
    }
}

impl std::error::Error for InstanceError {}

#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Busy,
    Timeout,
    WidgetPending,
    ScreenOff,
    SessionChanged,
    BootFailed,
    DebugRequired,
    CompanionDisconnected,
    InvalidArgument,
    InvalidInstanceName,
    InstanceNotFound,
    InstanceAlreadyExists,
    InstanceReplaced,
    InstanceNotRunning,
    InstanceRunning,
    QuickappUnavailable,
    PathNotFound,
    PermissionDenied,
    PathAlreadyExists,
    NoSpace,
    Unsupported,
    GuestError,
    GuestDisabled,
    GuestProtocol,
    TransportFailed,
    ReadbackFailed,
    ModuleFailed,
    DeviceOperationFailed,
}

#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationError {
    pub code: ErrorCode,
    pub message: String,
}

impl std::fmt::Display for OperationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.message.fmt(f)
    }
}
impl std::error::Error for OperationError {}

impl ErrorCode {
    pub fn with_message(self, message: impl Into<String>) -> OperationError {
        OperationError {
            code: self,
            message: message.into(),
        }
    }
}

impl OperationError {
    /// Use the same categories for local errors, worker replies and partial results.
    pub fn classify(error: &anyhow::Error) -> Self {
        Self::code_for(error, ErrorCode::DeviceOperationFailed).with_message(format!("{error:#}"))
    }

    pub(crate) fn new(error: anyhow::Error, default: ErrorCode) -> Self {
        Self::code_for(&error, default).with_message(format!("{error:#}"))
    }

    fn code_for(error: &anyhow::Error, default: ErrorCode) -> ErrorCode {
        if let Some(reason) = error.downcast_ref::<InstanceError>() {
            return match reason {
                InstanceError::InvalidName => ErrorCode::InvalidInstanceName,
                InstanceError::NotFound => ErrorCode::InstanceNotFound,
                InstanceError::AlreadyExists => ErrorCode::InstanceAlreadyExists,
                InstanceError::Replaced => ErrorCode::InstanceReplaced,
                InstanceError::NotRunning => ErrorCode::InstanceNotRunning,
                InstanceError::Running(_) => ErrorCode::InstanceRunning,
                InstanceError::QuickAppUnavailable(..) => ErrorCode::QuickappUnavailable,
            };
        }
        if let Some(failure) = error.downcast_ref::<Self>() {
            failure.code
        } else if let Some(failure) = error.downcast_ref::<install::Failure>() {
            failure.cause.code
        } else if let Some(failure) = error.downcast_ref::<crate::AppActionError>() {
            failure.cause.code
        } else if let Some(failure) = error.downcast_ref::<crate::settings::PublicationError>() {
            failure.cause.code
        } else if let Some(failure) = error.downcast_ref::<crate::InteractionError>() {
            failure.cause.code
        } else if error.is::<companion::phone::InvalidInput>() {
            ErrorCode::InvalidArgument
        } else if error.is::<companion::CompanionDisconnected>() {
            ErrorCode::CompanionDisconnected
        } else if let Some(guest::GuestError(errno)) = error.downcast_ref::<guest::GuestError>() {
            match errno {
                -2 => ErrorCode::PathNotFound,
                -1 | -13 | -30 => ErrorCode::PermissionDenied,
                -16 => ErrorCode::Busy,
                -17 => ErrorCode::PathAlreadyExists,
                -22 | -36 => ErrorCode::InvalidArgument,
                -28 => ErrorCode::NoSpace,
                -38 => ErrorCode::Unsupported,
                _ => ErrorCode::GuestError,
            }
        } else if let Some(link) = error.downcast_ref::<guest::LinkError>() {
            match link {
                guest::LinkError::Disabled => ErrorCode::GuestDisabled,
                guest::LinkError::Protocol => ErrorCode::GuestProtocol,
                _ => ErrorCode::TransportFailed,
            }
        } else if error.is::<tokio::sync::TryLockError>()
            || matches!(
                error.downcast_ref::<std::fs::TryLockError>(),
                Some(std::fs::TryLockError::WouldBlock)
            )
        {
            ErrorCode::Busy
        } else if error.is::<install::ReadbackFailure>() {
            ErrorCode::ReadbackFailed
        } else if error.is::<install::ModuleFailure>() {
            ErrorCode::ModuleFailed
        } else if error.is::<tokio::time::error::Elapsed>() {
            ErrorCode::Timeout
        } else if let Some(io) = error.downcast_ref::<std::io::Error>() {
            match io.kind() {
                std::io::ErrorKind::NotFound => ErrorCode::PathNotFound,
                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                    ErrorCode::PermissionDenied
                }
                std::io::ErrorKind::AlreadyExists => ErrorCode::PathAlreadyExists,
                std::io::ErrorKind::TimedOut => ErrorCode::Timeout,
                std::io::ErrorKind::InvalidInput => ErrorCode::InvalidArgument,
                _ => default,
            }
        } else {
            default
        }
    }

    pub(crate) fn debug_required() -> Self {
        ErrorCode::DebugRequired.with_message("本次运行未启用调试端口")
    }

    pub(crate) fn changed() -> Self {
        ErrorCode::SessionChanged.with_message("设备已复位或重启，原操作已中断")
    }

    pub(crate) fn transport(error: impl Into<anyhow::Error>) -> Self {
        Self::new(error.into(), ErrorCode::TransportFailed)
    }
}
