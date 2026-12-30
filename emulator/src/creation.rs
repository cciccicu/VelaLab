use std::fmt::{self, Display, Formatter};

/// The work currently being performed. Download counters are in bytes,
/// not a percentage of the whole creation procedure.
#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum CreateProgress {
    Preparing,
    Local,
    Cached,
    Connecting,
    Download {
        bytes: u64,
        total: Option<u64>,
        bytes_per_second: u64,
        finished: bool,
    },
    Verifying,
    Image,
    WritingData,
    Configuring,
    Tools,
    Saving,
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1048576 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MiB", bytes as f64 / 1048576.0),
    }
}

impl Display for CreateProgress {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Preparing => write!(f, "检查设备配置"),
            Self::Local => write!(f, "使用指定的本地固件"),
            Self::Cached => write!(f, "使用已缓存的固件"),
            Self::Connecting => write!(f, "连接固件下载源"),
            Self::Download {
                bytes,
                total,
                bytes_per_second,
                finished,
            } => {
                if finished {
                    return write!(
                        f,
                        "固件下载完成  {}  平均 {}/s",
                        size(bytes),
                        size(bytes_per_second)
                    );
                }
                write!(f, "下载固件  ")?;
                if let Some(total) = total {
                    write!(
                        f,
                        "{}%  {} / {}",
                        bytes * 100 / total,
                        size(bytes),
                        size(total)
                    )?;
                } else {
                    write!(f, "已下载 {}", size(bytes))?;
                }
                write!(f, "  {}/s", size(bytes_per_second))?;
                if let Some(total) = total
                    && bytes_per_second > 0
                    && bytes < total
                {
                    let seconds = (total - bytes).div_ceil(bytes_per_second);
                    write!(f, "  约剩 {}:{:02}", seconds / 60, seconds % 60)?;
                }
                Ok(())
            }
            Self::Verifying => write!(f, "检查固件格式、机型和版本"),
            Self::Image => write!(f, "解包固件并生成系统镜像"),
            Self::WritingData => write!(f, "初始化数据分区"),
            Self::Configuring => write!(f, "配置虚拟伴侣"),
            Self::Tools => write!(f, "写入调试工具配置"),
            Self::Saving => write!(f, "保存设备"),
        }
    }
}
