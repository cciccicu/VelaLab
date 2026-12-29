use anyhow::{Context, Result};
use clap::{Subcommand, ValueEnum};
use emulator::{
    Session,
    interconnect::{Batch, Cursor, Direction, Payload, PeerState},
};
use std::path::PathBuf;

#[derive(Clone, Copy, ValueEnum)]
pub enum Target {
    Astrobox,
    Builtin,
}

impl Target {
    pub async fn switch(self, session: &Session) -> Result<()> {
        match self {
            Self::Astrobox => {
                session.open_astrobox().await?;
                println!("已请求 AstroBox 接管，请在 Mirage Connect 查看连接结果");
            }
            Self::Builtin => {
                session.resume_companion().await?;
                println!("内置伴侣已连接");
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Peer {
    Connected,
    Disconnected,
    Uninstalled,
}

#[derive(Subcommand)]
pub enum Command {
    /// 模拟指定包名的手机端状态，仅对本次内置伴侣连接有效
    Peer { package: String, state: Peer },
    /// 发送 UTF-8 文本或文件原始字节
    Send {
        package: String,
        #[arg(required_unless_present = "file", conflicts_with = "file")]
        text: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// 读取消息记录，可按包名筛选
    Messages {
        package: Option<String>,
        /// 上次输出的续读位置，格式为 会话:序号
        #[arg(long, value_parser = parse_cursor)]
        cursor: Option<Cursor>,
        #[arg(long)]
        follow: bool,
    },
}

fn parse_cursor(value: &str) -> Result<Cursor> {
    let (session, after) = value
        .rsplit_once(':')
        .filter(|(s, _)| !s.is_empty())
        .context("请提供完整的续读位置（会话:序号）")?;
    Ok(Cursor {
        session: session.to_owned(),
        after: after.parse().context("消息序号无效")?,
    })
}

impl Command {
    pub async fn run(self, session: &Session) -> Result<()> {
        match self {
            Self::Peer { package, state } => {
                let state = match state {
                    Peer::Connected => PeerState::Connected,
                    Peer::Disconnected => PeerState::Disconnected,
                    Peer::Uninstalled => PeerState::Uninstalled,
                };
                session.set_interconnect_peer(&package, state).await?;
                println!("{package} 手机端状态通知已入队");
            }
            Self::Send {
                package,
                text,
                file,
            } => {
                let bytes = match file {
                    Some(path) => {
                        std::fs::read(&path).with_context(|| path.display().to_string())?
                    }
                    None => text.context("缺少消息")?.into_bytes(),
                };
                let id = session.send_interconnect(&package, bytes).await?;
                println!("#{id} 已入队，应用回复请查看 messages");
            }
            Self::Messages {
                package,
                cursor,
                follow,
            } => {
                let after = cursor.as_ref().map_or(0, |c| c.after);
                if follow {
                    let mut stream = session
                        .subscribe_interconnect(package.as_deref(), cursor.as_ref())
                        .await?;
                    let mut position = after;
                    loop {
                        position = show(stream.recv().await?, position);
                    }
                }
                show(
                    session
                        .interconnect_messages(package.as_deref(), cursor.as_ref())
                        .await?,
                    after,
                );
            }
        }
        Ok(())
    }
}

fn show(batch: Batch, after: u64) -> u64 {
    if batch.missed != 0 {
        eprintln!(
            "历史记录已缺失 #{} 至 #{}（筛选前）",
            after + 1,
            after + batch.missed
        );
    }
    for m in batch.messages {
        let direction = match m.direction {
            Direction::FromDevice => "设备 → 宿主",
            Direction::ToDevice => "宿主 → 设备",
        };
        let data = match m.data {
            Payload::Text(t) => t,
            Payload::Base64(b) => format!("base64 {b}"),
        };
        println!("#{} {} {direction} {} {data}", m.id, m.at, m.package);
    }
    println!(
        "下次续读  --cursor {}:{}",
        batch.cursor.session, batch.cursor.after
    );
    batch.cursor.after
}
