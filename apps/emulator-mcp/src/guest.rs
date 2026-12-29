//! Optional online operations. The host's status, logs and stop have no
//! guest dependency. No tool opens a debug port or restarts a session.
use crate::Server;
use anyhow::{Context, ensure};
use emulator::guest::{
    GuestDiagnostics, GuestEntry, GuestSettings, GuestStat, GuestStorage, GuestTasks,
};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Enable,
    Disable,
    Remove,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Configure {
    instance: String,
    action: Mode,
    /// 仅 enable 可指定。传入 zh_CN 等语言即启用首次虚拟配对确认、同步和初次引导设置。
    setup: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Diagnostics {
    instance: String,
    /// 同时读取任务表（含 CPU 和栈水位），大机型可能有上百条。
    #[serde(default)]
    tasks: bool,
    /// 可选的设备挂载点，如 /data
    storage: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct DiagnosticsReply {
    instance: String,
    diagnostics: GuestDiagnostics,
    tasks: Option<GuestTasks>,
    storage: Option<GuestStorage>,
}

fn page_size() -> usize {
    100
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Files {
    instance: String,
    /// 设备绝对路径。/ 为根目录
    path: String,
    #[serde(default)]
    offset: usize,
    #[serde(default = "page_size")]
    #[schemars(range(min = 1, max = 500))]
    limit: usize,
}

#[derive(Serialize, JsonSchema)]
pub(super) struct FilesReply {
    instance: String,
    path: String,
    stat: GuestStat,
    entries: Option<Vec<GuestEntry>>,
    next_offset: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Direction {
    Upload,
    Download,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Transfer {
    instance: String,
    direction: Direction,
    /// 设备上的完整文件路径
    path: String,
    /// MCP 服务端的绝对文件路径
    local: PathBuf,
    /// 仅上传时可显式允许替换设备上的同名文件
    #[serde(default)]
    replace: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum EditAction {
    Mkdir,
    Move,
    Remove,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Edit {
    instance: String,
    action: EditAction,
    path: String,
    /// 仅 move 需要，指定新的完整路径，不覆盖现有文件
    to: Option<String>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Shell {
    instance: String,
    /// 一条原厂 NSH 命令，原始文本输出可能包含固件错误
    command: String,
}

#[tool_router(router=guest_tools,vis="pub(super)")]
impl Server {
    /// 对已关机实例启用、关闭或移除 Guest Tools。不会删除用户数据。
    #[tool(annotations(destructive_hint = true))]
    async fn guest_configure(&self, Parameters(p): Parameters<Configure>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            ensure!(
                matches!(p.action, Mode::Enable) || p.setup.is_none(),
                "只有 enable 可指定 setup"
            );
            tokio::task::spawn_blocking(move || {
                match p.action {
                    Mode::Enable => d.configure_guest(Some(GuestSettings {
                        enabled: true,
                        setup: p.setup,
                    }))?,
                    Mode::Disable => d.disable_guest()?,
                    Mode::Remove => d.configure_guest(None)?,
                }
                Ok(json!({"instance":d.name(),"tools":d.guest_settings()?}))
            })
            .await?
        })
        .await
    }

    /// 在线查看设备内核、运行时间、堆、语言及宿主 QEMU 占用。需要 Guest Tools。
    #[tool(annotations(read_only_hint = true))]
    async fn guest_diagnostics(&self, Parameters(p): Parameters<Diagnostics>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            Ok(serde_json::to_value(DiagnosticsReply {
                instance: d.name().into(),
                diagnostics: d.guest_diagnostics().await?,
                tasks: if p.tasks {
                    Some(d.guest_tasks().await?)
                } else {
                    None
                },
                storage: if let Some(path) = p.storage {
                    Some(d.guest_storage(&path).await?)
                } else {
                    None
                },
            })?)
        })
        .await
    }

    /// 读取文件属性或分页浏览目录。kind 4 为目录、8 为文件、10 为链接。需要 Guest Tools。
    #[tool(annotations(read_only_hint = true))]
    async fn guest_files(&self, Parameters(p): Parameters<Files>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            ensure!((1..=500).contains(&p.limit), "limit 应在 1 到 500 之间");
            let stat = d.guest_stat(&p.path).await?;
            let (entries, next_offset) = if stat.directory() {
                let items = d.guest_list(&p.path).await?;
                ensure!(p.offset <= items.len(), "目录偏移超出范围");
                let end = (p.offset + p.limit).min(items.len());
                let next = (end < items.len()).then_some(end);
                (
                    Some(items.into_iter().skip(p.offset).take(p.limit).collect()),
                    next,
                )
            } else {
                (None, None)
            };
            Ok(serde_json::to_value(FilesReply {
                instance: d.name().into(),
                path: p.path,
                stat,
                entries,
                next_offset,
            })?)
        })
        .await
    }

    /// 通过设备实时文件系统上传或下载普通文件，下载始终拒绝覆盖。需要 Guest Tools。
    #[tool(annotations(destructive_hint = true))]
    async fn guest_transfer(&self, Parameters(p): Parameters<Transfer>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            ensure!(p.local.is_absolute(), "本地文件必须使用绝对路径");
            let bytes = match p.direction {
                Direction::Upload => d.guest_put(&p.local, &p.path, p.replace).await?,
                Direction::Download => {
                    ensure!(!p.replace, "下载不能指定 replace");
                    d.guest_get(&p.path, &p.local).await?
                }
            };
            Ok(json!({"instance":d.name(),"path":p.path,"local":p.local,"bytes":bytes}))
        })
        .await
    }

    /// 新建目录、移动或重命名、删除单个文件或空目录。需要 Guest Tools。
    #[tool(annotations(destructive_hint = true))]
    async fn guest_edit(&self, Parameters(p): Parameters<Edit>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            ensure!(
                matches!(p.action, EditAction::Move) || p.to.is_none(),
                "只有 move 可指定目标路径"
            );
            match p.action {
                EditAction::Mkdir => d.guest_mkdir(&p.path).await?,
                EditAction::Move => {
                    d.guest_rename(&p.path, p.to.as_deref().context("move 需要目标路径 to")?)
                        .await?
                }
                EditAction::Remove => d.guest_remove(&p.path).await?,
            }
            Ok(json!({"instance":d.name(),"path":p.path,"to":p.to,"applied":true}))
        })
        .await
    }

    /// 在本次明确开启调试的 Guest Tools 实例执行一条 NSH 命令。返回输出，不推断命令退出码。
    #[tool(annotations(destructive_hint = true))]
    async fn guest_shell(&self, Parameters(p): Parameters<Shell>) -> CallToolResult {
        self.on_device(&p.instance, |d| async move {
            let data = d.guest_command(&p.command).await?;
            Ok(json!({"instance":d.name(),"output":String::from_utf8_lossy(&data)}))
        })
        .await
    }
}
