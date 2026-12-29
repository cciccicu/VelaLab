//! Read-only deployment evidence. Program files are always written through
//! the regular paired installer. Neither an archive nor a directory listing
//! can supply paths to the host file system.
use super::{Client, GuestError, Session, data::NESTED, files::path_bytes};
use anyhow::{Context, Result, bail, ensure};
use artifacts::Contents;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{self, Cursor, Read},
};
use zip::ZipArchive;

struct File {
    size: u64,
    digest: [u8; 32],
}

/// Compare the full set of RPK program files (including META-INF), or the
/// installed binary of a .face. The latter excludes generated previews.
pub(crate) struct Program {
    pub id: String,
    pub bytes: u64,
    rpk: bool,
    files: BTreeMap<String, File>,
}

impl Program {
    /// Only constructed from the already inspected, immutable batch data.
    pub fn read(contents: &Contents, bytes: &[u8]) -> Result<Self> {
        let mut files = BTreeMap::new();
        let (id, rpk) = match contents {
            Contents::QuickApp(app) => {
                // Validate relative names against the longer of the two
                // supported roots. Each device resolves its own actual root.
                let dir = NESTED.program(&app.package)?;
                let mut zip = ZipArchive::new(Cursor::new(bytes))?;
                for i in 0..zip.len() {
                    let entry = zip.by_index(i)?;
                    if entry.is_dir() {
                        continue;
                    }
                    let path = entry.name().to_owned();
                    path_bytes(&format!("{dir}/{path}"))?;
                    ensure!(
                        !entry.name().contains('\\')
                            && entry
                                .unix_mode()
                                .is_none_or(|m| matches!(m & 0o170000, 0 | 0o100000)),
                        "无法核对非常规 RPK 路径"
                    );
                    let size = entry.size();
                    let mut digest = Sha256::new();
                    ensure!(
                        io::copy(&mut entry.take(size + 1), &mut digest)? == size,
                        "RPK 文件长度不符"
                    );
                    files.insert(
                        path,
                        File {
                            size,
                            digest: digest.finalize().into(),
                        },
                    );
                }
                (app.package.clone(), true)
            }
            Contents::Watchface(face) if !face.mwz => {
                files.insert(
                    "resource.bin".to_owned(),
                    File {
                        size: bytes.len() as u64,
                        digest: Sha256::digest(bytes).into(),
                    },
                );
                (face.id.clone(), false)
            }
            _ => bail!(
                crate::ErrorCode::InvalidArgument.with_message("内容核对仅支持 RPK 和二进制表盘")
            ),
        };
        let bytes = files.values().map(|f| f.size).sum();
        Ok(Self {
            id,
            bytes,
            rpk,
            files,
        })
    }

    pub fn count(&self) -> usize {
        self.files.len()
    }

    pub async fn difference(&self, d: &Session) -> Result<Option<String>> {
        let mut client = d.guest().await?;
        let root = if self.rpk {
            let root = client.app_layout(&self.id).await?.program(&self.id)?;
            // Removed files count as changes. Only walk expected directories.
            let mut pending = vec![root.clone()];
            while let Some(dir) = pending.pop() {
                for item in client.list(&dir).await? {
                    let path = format!("{dir}/{}", item.name);
                    let name = &path[root.len() + 1..];
                    match item.kind {
                        4 if self.contains_dir(name) => pending.push(path),
                        8 if self.files.contains_key(name) || self.generated_file(name) => (),
                        _ => return Ok(Some(path)),
                    }
                }
            }
            root
        } else {
            format!("{}/{}", crate::install::WATCHFACE_MARKET, self.id)
        };
        for (name, expected) in &self.files {
            let path = format!("{root}/{name}");
            if !client
                .same_file(&path, expected)
                .await
                .with_context(|| format!("核对设备文件 {path}"))?
            {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    fn contains_dir(&self, path: &str) -> bool {
        let start = format!("{path}/");
        self.files
            .range(start.clone()..)
            .next()
            .is_some_and(|(k, _)| k.starts_with(&start))
    }

    // Installers generate PNG previews or compile debug JavaScript beside
    // the source. Every RPK entry, including shipped bytecode, is hashed.
    fn generated_file(&self, path: &str) -> bool {
        let Some((stem, ext)) = path.rsplit_once('.') else {
            return false;
        };
        let source = match ext {
            "gpu" | "bin" => "png",
            "jsc" => "js",
            _ => return false,
        };
        self.files.contains_key(&format!("{stem}.{source}"))
    }
}

impl Client {
    async fn same_file(&mut self, path: &str, expected: &File) -> Result<bool> {
        let stat = match self.stat(path).await {
            Ok(s) => s,
            Err(e) if matches!(e.downcast_ref::<GuestError>(), Some(GuestError(-2))) => {
                return Ok(false);
            }
            Err(e) => return Err(e),
        };
        if !stat.regular() || stat.size != expected.size {
            return Ok(false);
        }
        let mut digest = Sha256::new();
        self.download_file(path, stat, &mut digest).await?;
        Ok(<[u8; 32]>::from(digest.finalize()) == expected.digest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_sidecars_need_a_source_in_the_same_directory() {
        let mut p = Program {
            id: "demo".into(),
            bytes: 1,
            rpk: true,
            files: BTreeMap::from([(
                "common/logo.png".into(),
                File {
                    size: 1,
                    digest: [0; 32],
                },
            )]),
        };
        assert!(p.contains_dir("common"));
        assert!(!p.contains_dir("com"));
        assert!(p.generated_file("common/logo.gpu"));
        assert!(p.generated_file("common/logo.bin"));
        assert!(!p.generated_file("other/logo.bin"));
        assert!(!p.generated_file("common/logo.js"));
        assert!(!p.generated_file("app.jsc"));
        p.files.insert(
            "app.js".into(),
            File {
                size: 1,
                digest: [0; 32],
            },
        );
        assert!(p.generated_file("app.jsc"));
        assert!(!p.generated_file("pages/app.jsc"));
    }
}
