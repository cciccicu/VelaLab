//! Sequential input for automation. The window API can still hold a Touch directly.
use crate::{Button, OperationError, Session};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use tokio::time::{Duration, sleep};

fn press_duration() -> u32 {
    100
}
fn swipe_duration() -> u32 {
    300
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum InputAction {
    /// 通过调试服务调用固件亮屏接口，已亮屏时跳过，不模拟触摸或按键。
    Wake {},
    /// 调用固件灭屏，是否显示 AOD 由固件决定。
    ScreenOff {},
    /// 开关本次开机的调试常亮，不阻止手动灭屏。
    KeepAwake { enabled: bool },
    /// 等待宿主机经过指定毫秒数，不发送输入。
    Delay { duration_ms: u32 },
    Tap {
        x: u16,
        y: u16,
        #[serde(default = "press_duration")]
        #[cfg_attr(feature = "api", schemars(range(min = 1, max = 10000)))]
        duration_ms: u32,
    },
    Swipe {
        x: u16,
        y: u16,
        to_x: u16,
        to_y: u16,
        #[serde(default = "swipe_duration")]
        #[cfg_attr(feature = "api", schemars(range(min = 1, max = 10000)))]
        duration_ms: u32,
    },
    Button {
        button: Button,
        #[serde(default = "press_duration")]
        #[cfg_attr(feature = "api", schemars(range(min = 1, max = 10000)))]
        duration_ms: u32,
    },
    Crown {
        /// 正数向下，负数向上，一次 1 到 64 步
        #[cfg_attr(feature="api",schemars(range(min=-64,max=64)))]
        steps: i16,
    },
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InputStep {
    Wake { sent: bool },
    ScreenOff,
    KeepAwake { enabled: bool },
    Delay { duration_ms: u32 },
    Tap,
    Swipe,
    Button,
    Crown,
}

impl InputStep {
    pub fn sent(&self) -> bool {
        !matches!(self, Self::Delay { .. } | Self::Wake { sent: false, .. })
    }
}

impl InputAction {
    async fn apply(self, session: &Session) -> Result<InputStep> {
        match self {
            Self::Wake {} => {
                let wake = session.wake().await?;
                Ok(InputStep::Wake { sent: wake.sent })
            }
            Self::ScreenOff {} => {
                session.screen_off().await?;
                Ok(InputStep::ScreenOff)
            }
            Self::KeepAwake { enabled } => {
                session.keep_awake(enabled).await?;
                Ok(InputStep::KeepAwake { enabled })
            }
            Self::Delay { duration_ms } => {
                session.check_sequence().await?;
                Ok(InputStep::Delay { duration_ms })
            }
            Self::Tap { x, y, duration_ms } => {
                session.tap([x, y], duration_ms).await?;
                Ok(InputStep::Tap)
            }
            Self::Swipe {
                x,
                y,
                to_x,
                to_y,
                duration_ms,
            } => {
                session.swipe([x, y], [to_x, to_y], duration_ms).await?;
                Ok(InputStep::Swipe)
            }
            Self::Button {
                button,
                duration_ms,
            } => {
                session.button(button, duration_ms).await?;
                Ok(InputStep::Button)
            }
            Self::Crown { steps } => {
                session.crown(steps).await?;
                Ok(InputStep::Crown)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InputDelivery {
    NotSent,
    Unknown,
}

#[derive(Debug)]
pub struct InteractionError {
    /// The next step (index completed.len()) failed. No later steps ran.
    pub completed: Vec<InputStep>,
    pub cause: OperationError,
    pub delivery: InputDelivery,
}

impl From<anyhow::Error> for InteractionError {
    fn from(error: anyhow::Error) -> Self {
        Self {
            completed: Vec::new(),
            delivery: crate::input::input_delivery(&error),
            cause: OperationError::classify(&error),
        }
    }
}

impl std::fmt::Display for InteractionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "输入步骤 {} 失败，{}",
            self.completed.len() + 1,
            self.cause
        )
    }
}

impl std::error::Error for InteractionError {}

impl Session {
    /// Run on one boot. The sequence stops on the first failure, including a
    /// reset during a delay. A completed step is not proof of a UI transition.
    pub async fn interact(
        &self,
        actions: &[InputAction],
    ) -> Result<Vec<InputStep>, InteractionError> {
        self.interact_until(actions, std::future::pending()).await
    }

    /// Cancel between gestures or during a host delay. A gesture in progress
    /// must finish (including release) before we stop sending input.
    pub async fn interact_until(
        &self,
        actions: &[InputAction],
        cancelled: impl std::future::Future<Output = ()>,
    ) -> Result<Vec<InputStep>, InteractionError> {
        tokio::pin!(cancelled);
        let mut completed = Vec::new();
        let result: Result<()> = async {
            ensure!(
                !actions.is_empty(),
                crate::ErrorCode::InvalidArgument.with_message("至少指定一个动作")
            );
            let session = self.clone().bind_sequence().await?;
            for action in actions {
                tokio::select! {
                    biased;
                    _ = &mut cancelled => anyhow::bail!("已取消后续输入"),
                    _ = async {
                        if let InputAction::Delay { duration_ms } = *action {
                            sleep(Duration::from_millis(duration_ms.into())).await;
                        }
                    } => {}
                }
                completed.push(action.apply(&session).await?);
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => Ok(completed),
            Err(cause) => Err(InteractionError {
                completed,
                ..cause.into()
            }),
        }
    }
}
