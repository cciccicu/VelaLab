use anyhow::{Result, ensure};
use emulator::offline::{Edit, Kind};
use std::{fs, path::PathBuf};

#[derive(clap::Subcommand)]
pub enum Action {
    /// 列出目录。只读镜像请加 --romfs
    List {
        partition: String,
        #[arg(default_value = "/")]
        path: String,
        #[arg(long)]
        romfs: bool,
    },
    /// 提取单个文件。只读镜像请加 --romfs
    Get {
        partition: String,
        path: String,
        local: PathBuf,
        #[arg(long)]
        romfs: bool,
    },
    /// 写入文件，用 --replace 明确覆盖原文件
    Put {
        partition: String,
        local: PathBuf,
        path: String,
        #[arg(long)]
        replace: bool,
    },
    /// 新建目录
    Mkdir { partition: String, path: String },
    /// 移动分区内的文件或目录
    Move {
        partition: String,
        path: String,
        to: String,
    },
    /// 移除文件或空目录
    Remove { partition: String, path: String },
    /// 导出完整 ROMFS 镜像
    ExportRomfs { partition: String, local: PathBuf },
    /// 替换整个 ROMFS 镜像
    ReplaceRomfs { partition: String, local: PathBuf },
    /// 查询工厂分区标识和镜像状态
    FactoryInfo,
    /// 用有效根修复工厂分区的镜像副本
    RestoreFactoryMirror,
}

fn save(local: PathBuf, data: &[u8]) -> Result<()> {
    use std::io::Write;
    fs::File::create_new(&local)?.write_all(data)?;
    println!("已保存 {} 字节到 {}", data.len(), local.display());
    Ok(())
}
impl Action {
    pub(super) fn run(self, device: &emulator::Device) -> Result<()> {
        let mut storage = device.offline()?;
        match self {
            Self::List {
                partition,
                path,
                romfs,
            } => {
                let items = if romfs {
                    storage.romfs(&partition)?.list(&path)?
                } else {
                    storage.files(&partition)?.list(&path)?
                };
                for item in items {
                    let kind = match item.kind {
                        Kind::Directory => "目录",
                        Kind::File => "文件",
                        Kind::Link => "链接",
                        Kind::Special => "特殊",
                    };
                    println!("{kind}  {}  {}", item.size, item.name);
                }
                return Ok(());
            }
            Self::Get {
                partition,
                path,
                local,
                romfs,
            } => {
                return if romfs {
                    save(local, storage.romfs(&partition)?.read(&path, usize::MAX)?)
                } else {
                    save(local, &storage.files(&partition)?.read(&path, usize::MAX)?)
                };
            }
            Self::Put {
                partition,
                path,
                local,
                replace,
            } => {
                ensure!(local.is_file(), "请选择本地文件");
                storage.edit_files(
                    &partition,
                    &[Edit::Put {
                        path: &path,
                        data: &fs::read(local)?,
                        replace,
                    }],
                )?;
            }
            Self::Mkdir { partition, path } => {
                storage.edit_files(&partition, &[Edit::Mkdir(&path)])?
            }
            Self::Move {
                partition,
                path,
                to,
            } => storage.edit_files(
                &partition,
                &[Edit::Rename {
                    from: &path,
                    to: &to,
                }],
            )?,
            Self::Remove { partition, path } => {
                storage.edit_files(&partition, &[Edit::Remove(&path)])?
            }
            Self::ExportRomfs { partition, local } => {
                return save(local, storage.romfs(&partition)?.image());
            }
            Self::ReplaceRomfs { partition, local } => {
                storage.replace_romfs(&partition, &fs::read(local)?)?
            }
            Self::FactoryInfo => return crate::json(&storage.factory_info()?),
            Self::RestoreFactoryMirror => {
                if !storage.restore_factory_mirror()? {
                    println!("无需修复");
                    return Ok(());
                }
            }
        }
        println!("已写入关机实例");
        Ok(())
    }
}
