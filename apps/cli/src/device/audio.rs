use super::Switch;
use anyhow::{Result, bail};
use clap::Subcommand;
use emulator::{
    Session,
    hardware::audio::{Output, PcmFormat},
};
use std::path::PathBuf;
use velalab_device_io::audio::{self, Port};

#[derive(Subcommand)]
pub enum Command {
    /// 查看设备音频输入、输出和队列
    Status(crate::Output),
    /// 注入整数 PCM WAV。原始 PCM 文件须同时提供 --rate、--channels 和 --bits
    Feed {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        file: PathBuf,
        #[arg(long)]
        rate: Option<u32>,
        #[arg(long)]
        channels: Option<u8>,
        #[arg(long)]
        bits: Option<u8>,
    },
    /// 清空尚未消费的麦克风数据
    Clear,
    /// 每次开启都会替换该端口上次捕获的数据，关闭后仍可导出
    Capture { port: Port, state: Switch },
    /// 将当前窗口保存到新文件，.wav 写 WAV，其他后缀写原始 PCM
    Export {
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        port: Port,
        file: PathBuf,
    },
}

fn format(f: Option<PcmFormat>) -> String {
    f.map_or_else(
        || "未确定格式".into(),
        |f| {
            format!(
                "{} Hz  {} 声道  {} 位",
                f.sample_rate_hz, f.channels, f.bits
            )
        },
    )
}

fn stream_stats(stream: &emulator::hardware::audio::Stream) {
    println!(
        "  启动 {} 次  停止 {} 次  累计 {} 个采样、{} 帧  当前流 {} 帧",
        stream.starts, stream.stops, stream.samples, stream.frames, stream.stream_frames
    );
}

fn output(name: &str, o: Output) {
    println!(
        "{name}  {}  {}  {}  窗口 {}  帧 [{}..{})",
        format(o.stream.format),
        if o.stream.active {
            "播放中"
        } else {
            "未播放"
        },
        if o.capture {
            "正在捕获"
        } else {
            "捕获已关闭"
        },
        o.epoch,
        o.first,
        o.next
    );
    stream_stats(&o.stream);
}

impl Command {
    pub async fn run(self, session: &Session) -> Result<()> {
        let audio = session.audio();
        match self {
            Self::Status(options) => {
                let status = audio.status().await?;
                if options.json {
                    return crate::json(&status);
                }
                println!("复位代次  {}", status.boot_generation);
                let m = status.microphone;
                println!(
                    "麦克风  {}  {}  已读取 {} 帧  补静音 {} 帧  丢弃 {} 帧",
                    format(m.stream.format),
                    if m.stream.active {
                        "录音中"
                    } else {
                        "未录音"
                    },
                    m.consumed,
                    m.silence,
                    m.discarded
                );
                println!(
                    "输入队列  {}  {} 帧  可用 {} 字节",
                    format(m.queue.format),
                    m.queue.frames,
                    m.queue.free_bytes
                );
                stream_stats(&m.stream);
                println!(
                    "  已提交 {} 帧  传输中 {}",
                    m.submitted,
                    super::yes_no(Some(m.in_flight))
                );
                if m.queue.mismatch {
                    eprintln!("输入格式与当前录音格式不匹配，设备正在接收静音");
                }
                output("内置输出 internal-dac", status.internal_dac);
                if let Some(speaker) = status.speaker {
                    output("扬声器 speaker-i2s", speaker);
                }
            }
            Self::Feed {
                json,
                file,
                rate,
                channels,
                bits,
            } => {
                let raw = match (rate, channels, bits) {
                    (Some(sample_rate_hz), Some(channels), Some(bits)) => Some(PcmFormat {
                        sample_rate_hz,
                        channels,
                        bits,
                    }),
                    (None, None, None) => None,
                    _ => bail!("原始 PCM 需同时提供 --rate、--channels 和 --bits"),
                };
                let (fmt, pcm) = audio::load(&file, raw)?;
                audio.feed_microphone(fmt, &pcm).await?;
                if json {
                    return crate::json(
                        &serde_json::json!({"format":fmt,"bytes":pcm.len(),"queued":true}),
                    );
                }
                println!("麦克风已入队  {}  {} 字节", format(Some(fmt)), pcm.len());
            }
            Self::Clear => {
                audio.clear_microphone().await?;
                println!("已清空麦克风队列");
            }
            Self::Capture { port, state } => {
                let enabled = state.enabled();
                audio.set_capture(port.into(), enabled).await?;
                println!(
                    "{}",
                    if enabled {
                        "已开启捕获"
                    } else {
                        "已关闭捕获，保留当前窗口"
                    }
                );
            }
            Self::Export { port, file, json } => {
                let block = audio.playback_since(port.into(), None).await?;
                audio::export(&file, block.format, &block.pcm)?;
                if json {
                    return crate::json(&serde_json::json!({
                        "path":file,"format":block.format,"first_frame":block.first.frame,"next_frame":block.next.frame
                    }));
                }
                println!(
                    "{}  {}  帧 [{}..{})",
                    file.display(),
                    format(block.format),
                    block.first.frame,
                    block.next.frame
                );
            }
        }
        Ok(())
    }
}
