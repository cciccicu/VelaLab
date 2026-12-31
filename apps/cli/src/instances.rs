use anyhow::{Context, Result, ensure};
use clap::{Args, Subcommand};
use emulator::{
    ConfigUpdate, CreateProgress, DebugService, DevelopmentSetup, DeviceConfig, SetupChange,
};
use emulator::{MODELS, QuickAppNote, ScreenShape, local_host};
use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthStr;

#[derive(Subcommand)]
pub enum Emulator {
    /// 查看设备代号、AstroBox 别名和可选固件
    Presets {
        /// 显示每个固件版本的下载地址
        #[arg(long)]
        details: bool,
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
    /// 查看已创建的实例
    List(crate::Output),
    /// 从原厂固件创建独立实例，不预装快应用
    Create {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        /// 小米设备代号或 AstroBox 资源 ID，可指定固件版本
        #[arg(value_name = "PRESET[@VERSION]")]
        preset: String,
        /// 实例标识，供命令和存档目录使用，例如 band10
        instance: String,
        /// 指定本地原厂全量固件
        #[arg(long)]
        ota: Option<PathBuf>,
        #[command(flatten)]
        config: Settings,
    },
    /// 查看实例配置。停机后可修改，未指定的设置保持原值
    Config {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        instance: String,
        #[command(flatten)]
        config: Settings,
        /// 清除开发初始化授权
        #[arg(long, conflicts_with = "setup")]
        clear_setup: bool,
    },
    /// 复制已关机实例的存储，生成独立实例
    Clone {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        instance: String,
        destination: String,
        #[arg(long)]
        display_name: Option<String>,
    },
    /// 用原厂固件重建已关机实例，清除设备数据
    Reset {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        instance: String,
        #[arg(long)]
        ota: Option<PathBuf>,
        #[arg(long, required = true)]
        confirm: bool,
    },
    /// 查看固件缓存。--remove 只移除工具管理的指定全量包
    Cache {
        #[arg(long, value_name = "PRESET@VERSION")]
        remove: Option<String>,
        /// 同时列出未缓存的版本
        #[arg(long, conflicts_with = "remove")]
        details: bool,
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
    /// 删除已停止的实例和它的全部存档
    Delete {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        instance: String,
    },
}

#[derive(Args)]
pub struct Settings {
    /// 显示名称，可包含中文和空格，改名不改变实例标识
    #[arg(long)]
    display_name: Option<String>,
    /// 启用、停用或移除设备调试服务。停用保留配置
    #[arg(long, value_parser=["enabled","disabled","removed"])]
    debug_service: Option<String>,
    /// 授权自动确认首次虚拟配对、跳过教程并同步语言，如 zh_CN
    #[arg(long, value_name = "LOCALE")]
    setup: Option<String>,
}

impl Settings {
    fn update(self, clear_setup: bool) -> ConfigUpdate {
        ConfigUpdate {
            display_name: self.display_name,
            debug_service: self.debug_service.map(|state| match state.as_str() {
                "enabled" => DebugService::Enabled,
                "disabled" => DebugService::Disabled,
                "removed" => DebugService::Removed,
                _ => unreachable!(),
            }),
            development_setup: if clear_setup {
                SetupChange::Clear
            } else if let Some(language) = self.setup {
                SetupChange::Set(DevelopmentSetup { language })
            } else {
                SetupChange::Keep
            },
        }
    }
}

pub fn device_name(d: &emulator::DeviceInfo) -> String {
    if d.display_name == d.model_name {
        d.display_name.clone()
    } else {
        format!("{} · {}", d.display_name, d.model_name)
    }
}

fn print_config(config: DeviceConfig) {
    println!("设备名称  {}", config.display_name);
    print_setup(config);
}

pub fn print_setup(config: DeviceConfig) {
    let service = match config.debug_service {
        DebugService::Enabled => "已启用",
        DebugService::Disabled => "已停用",
        DebugService::Removed => "未安装",
    };
    println!("调试服务  {service}（已保存配置）");
    match config.development_setup {
        Some(setup) => println!(
            "开发初始化  自动确认首次虚拟配对，跳过教程，语言 {}",
            setup.language
        ),
        None => println!("开发初始化  未授权"),
    }
}

pub(super) fn resolve_board(preset: &str) -> Option<&'static str> {
    let mut models = MODELS
        .iter()
        .filter(|m| m.board == preset || m.astrobox_id == preset);
    let first = models.next()?;
    if models.next().is_none() {
        return Some(first.board);
    }
    // Never use catalog order to pick the standard variant of a shared resource.
    Some(match preset {
        "xmb9" => "n66",
        "xmb9p" => "n67",
        "xmws3" => "n62",
        "xmws4" => "o62",
        "xmws5" => "p62",
        "xmrw6" => "p65",
        _ => return None,
    })
}

pub(super) fn parse_preset(input: &str) -> Result<(&'static str, Option<&str>)> {
    let (preset, version) = match input.split_once('@') {
        Some((p, v)) => {
            ensure!(
                !v.is_empty() && !v.contains('@'),
                "请指定有效固件版本，例如 n67@3.1.190"
            );
            (p, Some(v))
        }
        None => (input, None),
    };
    let board = resolve_board(preset)
        .with_context(|| format!("无法确定预设 {preset}，请查看 velalab emulator presets"))?;
    Ok((board, version))
}

async fn creation_cancelled() -> io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _ = terminate.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await
}

fn creation_progress() -> impl FnMut(CreateProgress) {
    let interactive = io::stderr().is_terminal();
    let mut last_log: Option<Instant> = None;
    let mut width = 0usize;
    move |progress| {
        let live = matches!(
            progress,
            CreateProgress::Download {
                finished: false,
                ..
            }
        );
        if live && !interactive {
            if last_log.is_some_and(|last| last.elapsed() < Duration::from_secs(5)) {
                return;
            }
            last_log = Some(Instant::now());
        }
        let mut stderr = io::stderr().lock();
        let line = progress.to_string();
        let columns = line.width();
        let padding = width.saturating_sub(columns);
        if live && interactive {
            let _ = write!(stderr, "\r{line}{:padding$}", "");
            let _ = stderr.flush();
            width = columns;
        } else {
            let prefix = if width > 0 { "\r" } else { "" };
            let _ = writeln!(stderr, "{prefix}{line}{:padding$}", "");
            width = 0;
        }
    }
}

impl Emulator {
    pub async fn run(self) -> Result<()> {
        match self {
            Self::Presets { json, details } => {
                let presets = MODELS.iter().map(|m| {
                    let alias =
                        (resolve_board(m.astrobox_id) == Some(m.board)).then_some(m.astrobox_id);
                    (m, alias)
                });
                if json {
                    let rows = presets.map(|(m, alias)| {
                        let versions = m.versions.iter().map(|f| f.version).collect::<Vec<_>>();
                        let notes = m.versions.iter()
                            .filter_map(|f| f.quick_app_note.map(|note| (f.version,note)))
                            .collect::<std::collections::BTreeMap<_,_>>();
                        let mut item = serde_json::json!({
                            "board": m.board, "name": m.name, "astrobox_id": m.astrobox_id, "alias": alias,
                            "experimental": m.experimental, "screen": m.screen, "shape": m.shape,
                            "corner_radius": m.corner_radius, "default_version": versions[0],
                            "versions": versions, "quick_app_notes": notes,
                        });
                        if details {
                            item["firmware"] = serde_json::to_value(m.versions)?;
                        }
                        Ok(item)
                    }).collect::<Result<Vec<_>>>()?;
                    return crate::json(&rows);
                }
                crate::table(
                    &[
                        "预设",
                        "设备",
                        "资源目标",
                        "别名",
                        "屏幕",
                        "固件（首项为默认）",
                    ],
                    presets
                        .map(|(m, alias)| {
                            vec![
                                m.board.into(),
                                format!(
                                    "{}{}",
                                    m.name,
                                    if m.experimental { "（实验）" } else { "" }
                                ),
                                m.astrobox_id.into(),
                                alias.unwrap_or("-").into(),
                                format!(
                                    "{}×{} {} R{}",
                                    m.screen[0],
                                    m.screen[1],
                                    match m.shape {
                                        ScreenShape::Pill => "胶囊",
                                        ScreenShape::RoundedRect => "圆角矩形",
                                        ScreenShape::Round => "圆形",
                                    },
                                    m.corner_radius
                                ),
                                m.versions
                                    .iter()
                                    .map(|v| match v.quick_app_note {
                                        Some(QuickAppNote::NoService) => {
                                            format!("{}（无快应用服务）", v.version)
                                        }
                                        Some(QuickAppNote::LaunchCrash) => {
                                            format!("{}（快应用无法启动）", v.version)
                                        }
                                        None => v.version.to_owned(),
                                    })
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            ]
                        })
                        .collect(),
                )?;
                if details {
                    for m in MODELS {
                        for f in m.versions {
                            println!("{}@{}  {}", m.board, f.version, f.url);
                        }
                    }
                }
            }
            Self::List(output) => {
                let host = local_host()?;
                let mut instances = Vec::new();
                let mut issues = Vec::new();
                for row in host.devices()? {
                    match row {
                        Ok(d) => instances.push(d),
                        Err(issue) => issues.push(issue),
                    }
                }
                if output.json {
                    return crate::json(
                        &serde_json::json!({"directory":host.instances_dir(),"instances":instances,"issues":issues}),
                    );
                }
                println!("实例目录  {}", host.instances_dir().display());
                for issue in issues {
                    eprintln!("{}  无法读取  {}", issue.instance, issue.error);
                }
                crate::table(
                    &["实例标识", "名称 / 机型", "预设", "固件", "屏幕", "状态"],
                    instances
                        .into_iter()
                        .map(|d| {
                            let name = device_name(&d);
                            vec![
                                d.instance,
                                name,
                                d.model,
                                d.version,
                                format!("{}×{}", d.screen[0], d.screen[1]),
                                d.pid.map_or_else(
                                    || "已停止".into(),
                                    |pid| format!("运行中  PID {pid}"),
                                ),
                            ]
                        })
                        .collect(),
                )?;
            }
            Self::Create {
                json,
                preset,
                instance,
                ota,
                config,
            } => {
                let (board, version) = parse_preset(&preset)?;
                let host = local_host()?;
                let settings = config.update(false);
                let create = host.create_with_progress(
                    board,
                    version,
                    &instance,
                    ota.as_deref(),
                    settings,
                    creation_progress(),
                );
                let cfg = tokio::select! {
                    result = create => result,
                    signal = creation_cancelled() => {
                        signal?;
                        anyhow::bail!("创建已取消");
                    }
                }
                .inspect_err(|_| {
                    if io::stderr().is_terminal() {
                        eprintln!();
                    }
                })?;
                if json {
                    return crate::json(
                        &serde_json::json!({"instance":instance,"model":board,"version":cfg.version}),
                    );
                }
                println!("已创建 {instance}  {board}  固件 {}", cfg.version);
            }
            Self::Config {
                json,
                instance,
                config,
                clear_setup,
            } => {
                let d = local_host()?.device(&instance)?;
                let unchanged = !clear_setup
                    && config.display_name.is_none()
                    && config.debug_service.is_none()
                    && config.setup.is_none();
                let settings = if unchanged {
                    d.config()?
                } else {
                    d.update_config(config.update(clear_setup))?
                };
                if json {
                    return crate::json(&settings);
                }
                print_config(settings);
                if !unchanged {
                    println!("配置已保存");
                }
            }
            Self::Clone {
                json,
                instance,
                destination,
                display_name,
            } => {
                local_host()?
                    .device(&instance)?
                    .offline()?
                    .clone_to(&destination, display_name)?;
                if json {
                    return crate::json(
                        &serde_json::json!({"source":instance,"destination":destination}),
                    );
                }
                println!("已从 {instance} 克隆到 {destination}");
            }
            Self::Reset {
                json,
                instance,
                ota,
                confirm,
            } => {
                ensure!(confirm, "恢复出厂设置需要 --confirm");
                let reset = local_host()?
                    .device(&instance)?
                    .offline()?
                    .factory_reset(ota.as_deref())?;
                if let Some(error) = reset.cleanup_error {
                    eprintln!("旧存储清理失败  {error:#}")
                }
                if json {
                    return crate::json(
                        &serde_json::json!({"instance":instance,"version":reset.identity.version}),
                    );
                }
                println!("已恢复出厂设置  {instance}  {}", reset.identity.version);
            }
            Self::Cache {
                remove,
                json,
                details,
            } => {
                let host = local_host()?;
                if let Some(preset) = remove {
                    let (board, version) = parse_preset(&preset)?;
                    let outcome = host.remove_cached_firmware(
                        board,
                        version.context("指定缓存需要机型和版本，例如 n67@3.1.190")?,
                    )?;
                    if json {
                        crate::json(&outcome)?;
                    }
                    match outcome {
                        emulator::CacheRemoval::Missing if !json => println!("未缓存 {preset}"),
                        emulator::CacheRemoval::Protected => {
                            anyhow::bail!("文件不属于可清理的受管缓存，已保留")
                        }
                        emulator::CacheRemoval::Removed {
                            bytes,
                            marker_error,
                        } => {
                            if !json {
                                println!("已清理 {bytes} 字节");
                            }
                            if let Some(e) = marker_error {
                                eprintln!("缓存标记清理失败  {e}")
                            }
                        }
                        _ => {}
                    }
                } else {
                    let mut cache = host.firmware_cache()?;
                    if !details {
                        cache
                            .files
                            .retain(|_, e| e.state != emulator::CacheState::Missing);
                    }
                    if json {
                        return crate::json(&cache);
                    }
                    for (file, entry) in cache.files {
                        let versions = entry
                            .versions
                            .iter()
                            .map(|v| format!("{}@{}", v.board, v.version))
                            .collect::<Vec<_>>()
                            .join("、");
                        let state = match entry.state {
                            emulator::CacheState::WrongSize => "大小不符",
                            emulator::CacheState::NotRegular => "非常规文件",
                            emulator::CacheState::Missing => "未缓存",
                            emulator::CacheState::Present => "已缓存",
                        };
                        let managed = if entry.managed { "受管" } else { "非受管" };
                        println!(
                            "{versions}  {} / {} 字节  {state}  {managed}  {file}",
                            entry.cached_bytes, entry.download_bytes
                        );
                    }
                    println!("本地固件共 {} 字节", cache.cached_bytes);
                }
            }
            Self::Delete { instance, json } => {
                local_host()?.device(&instance)?.delete()?;
                if json {
                    return crate::json(&serde_json::json!({"removed":instance}));
                }
                println!("已删除 {instance}");
            }
        }
        Ok(())
    }
}
