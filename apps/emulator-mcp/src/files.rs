//! Device files and the optional live shell. Neither opens debug ports.
use crate::Server;
use anyhow::ensure;
use emulator::ErrorCode;
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;

fn page_size() -> usize {
    100
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum FileAction {
    List {
        #[serde(default)]
        offset: usize,
        #[serde(default = "page_size")]
        #[schemars(range(min = 1, max = 500))]
        limit: usize,
    },
    Stat {},
    Upload {
        local: PathBuf,
        /// 允许替换设备上的同名文件。
        #[serde(default)]
        replace: bool,
    },
    Download {
        local: PathBuf,
    },
    Mkdir {},
    Move {
        to: String,
    },
    /// 删除单个文件或空目录。
    Remove {},
}

#[derive(Deserialize, JsonSchema)]
#[schemars(extend("unevaluatedProperties" = false))]
struct Files {
    instance: String,
    /// 仅关机实例填写分区名，例如 data。此时 path 相对分区根，以 / 开头。
    offline_partition: Option<String>,
    /// 设备上的完整路径。/ 为根目录。
    path: String,
    #[serde(flatten)]
    action: FileAction,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Shell {
    instance: String,
    /// 一条原厂 NSH 命令，原始文本输出可能包含固件错误
    command: Option<String>,
}

#[tool_router(router=file_tools,vis="pub(super)")]
impl Server {
    /// 在线文件需设备调试服务。关机文件显式传 offline_partition，支持除 stat 外的目录和传输操作。分页浏览目录、查询属性、传输文件、建目录、移动或删除文件及空目录。local 为服务端绝对路径。上传覆盖须传 replace:true，移动传完整目标路径 to。
    #[tool(annotations(destructive_hint = true))]
    async fn device_files(&self, Parameters(p): Parameters<Files>) -> CallToolResult {
        if let Some(partition) = p.offline_partition {
            return self
                .on_device(&p.instance, |d| async move {
                    tokio::task::spawn_blocking(move || offline(d, &partition, &p.path, p.action))
                        .await?
                })
                .await;
        }
        self.on_session(&p.instance, |d| async move {
            use FileAction::*;
            let path = p.path;
            let mut result = match p.action {
                List { offset, limit } => {
                    ensure!(
                        (1..=500).contains(&limit),
                        ErrorCode::InvalidArgument.with_message("limit 应在 1 到 500 之间")
                    );
                    let (entries, next) =
                        emulator::guest::list_page(&d, &path, offset, limit).await?;
                    json!({"entries":entries,"next_offset":next})
                }
                Stat {} => json!({"stat":d.files().stat(&path).await?}),
                Upload { local, replace } => {
                    ensure!(
                        local.is_absolute(),
                        ErrorCode::InvalidArgument.with_message("本地文件必须使用绝对路径")
                    );
                    let bytes = d.files().put(&local, &path, replace).await?;
                    json!({"local":local,"bytes":bytes})
                }
                Download { local } => {
                    ensure!(
                        local.is_absolute(),
                        ErrorCode::InvalidArgument.with_message("本地文件必须使用绝对路径")
                    );
                    let bytes = d.files().get(&path, &local).await?;
                    json!({"local":local,"bytes":bytes})
                }
                Mkdir {} => {
                    d.files().mkdir(&path).await?;
                    json!({"applied":true})
                }
                Move { to } => {
                    d.files().rename(&path, &to).await?;
                    json!({"applied":true,"to":to})
                }
                Remove {} => {
                    d.files().remove(&path).await?;
                    json!({"applied":true})
                }
            };
            result["path"] = json!(path);
            Ok(result)
        })
        .await
    }

    /// 省略 command 查询本机 NSH 命令和内置应用。提供 command 时在已启用调试服务且本次以 debug 启动的设备执行一条 NSH 命令。返回输出，不推断命令退出码。
    #[tool(annotations(destructive_hint = true))]
    async fn device_shell(&self, Parameters(p): Parameters<Shell>) -> CallToolResult {
        self.on_session(&p.instance, |d| async move {
            let Some(command) = p.command else {
                return Ok(serde_json::to_value(d.nsh_commands().await?)?);
            };
            let data = d.shell(&command).await?;
            Ok(json!({"output":String::from_utf8_lossy(&data)}))
        })
        .await
    }
}

fn offline(
    d: emulator::Device,
    partition: &str,
    path: &str,
    action: FileAction,
) -> anyhow::Result<serde_json::Value> {
    use emulator::offline::Edit;
    use std::{fs, io::Write};
    let mut guard = d.offline()?;
    let mut out = match action {
        FileAction::List { offset, limit } => {
            ensure!((1..=500).contains(&limit), "limit 应在 1 到 500 之间");
            let entries = guard.files(partition)?.list(path)?;
            let end = offset.saturating_add(limit).min(entries.len());
            json!({"offline_entries":&entries[offset.min(end)..end],"next_offset":(end<entries.len()).then_some(end)})
        }
        FileAction::Stat {} => anyhow::bail!("关机分区请用 list 获取文件信息"),
        FileAction::Upload { local, replace } => {
            ensure!(local.is_absolute(), "本地文件必须使用绝对路径");
            let data = fs::read(&local)?;
            guard.edit_files(
                partition,
                &[Edit::Put {
                    path,
                    data: &data,
                    replace,
                }],
            )?;
            json!({"local":local,"bytes":data.len()})
        }
        FileAction::Download { local } => {
            ensure!(local.is_absolute(), "本地文件必须使用绝对路径");
            let data = guard.files(partition)?.read(path, usize::MAX)?;
            fs::File::create_new(&local)?.write_all(&data)?;
            json!({"local":local,"bytes":data.len()})
        }
        FileAction::Mkdir {} => {
            guard.edit_files(partition, &[Edit::Mkdir(path)])?;
            json!({"applied":true})
        }
        FileAction::Remove {} => {
            guard.edit_files(partition, &[Edit::Remove(path)])?;
            json!({"applied":true})
        }
        FileAction::Move { to } => {
            guard.edit_files(
                partition,
                &[Edit::Rename {
                    from: path,
                    to: &to,
                }],
            )?;
            json!({"applied":true,"to":to})
        }
    };
    out["path"] = json!(path);
    Ok(out)
}
