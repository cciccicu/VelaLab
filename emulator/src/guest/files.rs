//! Paths are absolute NuttX paths. Never open, mount or copy a live disk
//! image. The firmware decides permissions, names and mount semantics.
use super::{Client, GuestError, Session, protocol, wire::*, word};
use crate::ErrorCode;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestEntry {
    pub name: String,
    /// NuttX d_type (4 directory, 8 regular, 10 symbolic link).
    pub kind: u8,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "api", derive(schemars::JsonSchema))]
pub struct GuestStat {
    pub mode: u32,
    pub size: u64,
    pub mtime: i64,
}

impl GuestStat {
    pub fn directory(&self) -> bool {
        self.mode & 0xf000 == 0x4000
    }
    pub fn regular(&self) -> bool {
        self.mode & 0xf000 == 0x8000
    }
}

pub(super) const MAX_PATH_BYTES: usize = 255;

pub(super) fn validate_relative(path: &str) -> Result<()> {
    ensure!(
        !path.chars().any(char::is_control)
            && path.split('/').all(|part| !matches!(part, "" | "." | "..")),
        ErrorCode::InvalidArgument.with_message("设备路径不能含空段、点路径或控制字符")
    );
    Ok(())
}

pub(super) fn path_bytes(path: &str) -> Result<Vec<u8>> {
    ensure!(path.len() <= MAX_PATH_BYTES, GuestError(-36));
    let rest = path
        .strip_prefix('/')
        .with_context(|| ErrorCode::InvalidArgument.with_message("设备路径须以 / 开头"))?;
    if !rest.is_empty() {
        validate_relative(rest)?;
    }
    let mut bytes = path.as_bytes().to_vec();
    bytes.push(0);
    Ok(bytes)
}

fn decode_directory(page: &[u8], entries: &mut Vec<GuestEntry>) -> Result<()> {
    let mut rest = page;
    while let Some((&kind, name)) = rest.split_first() {
        let end = memchr::memchr(0, name).context("目录项缺少结束符")?;
        ensure!((1..=255).contains(&end), "目录项长度无效");
        let text = std::str::from_utf8(&name[..end]).context("目录项不是 UTF-8")?;
        ensure!(
            !matches!(text, "." | "..") && !text.contains('/'),
            "设备返回无效文件名"
        );
        entries.push(GuestEntry {
            name: text.to_owned(),
            kind,
        });
        rest = &name[end + 1..];
    }
    Ok(())
}

impl Client {
    pub(super) async fn stat(&mut self, path: &str) -> Result<GuestStat> {
        let b = self.exchange(Op::Stat, 0, &path_bytes(path)?).await?.data;
        ensure!(b.len() == 20, protocol("设备元数据格式无效"));
        Ok(GuestStat {
            mode: word(&b, 0),
            size: u64::from_le_bytes(b[4..12].try_into()?),
            mtime: i64::from_le_bytes(b[12..20].try_into()?),
        })
    }

    pub(super) async fn rename(&mut self, src: &str, dest: &str, replace: bool) -> Result<()> {
        let mut paths = path_bytes(src)?;
        paths.extend(path_bytes(dest)?);
        self.exchange(Op::Rename, u32::from(replace), &paths)
            .await?;
        Ok(())
    }

    pub(super) async fn list(&mut self, path: &str) -> Result<Vec<GuestEntry>> {
        Ok(self.list_page(path, 0, usize::MAX).await?.0)
    }

    async fn list_page(
        &mut self,
        path: &str,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<GuestEntry>, Option<usize>)> {
        let bytes = path_bytes(path)?;
        let mut entries = Vec::new();
        let out_of_range = || ErrorCode::InvalidArgument.with_message("目录偏移超出范围");
        let next = loop {
            let skip = u32::try_from(offset + entries.len()).with_context(out_of_range)?;
            let page = self.exchange(Op::List, skip, &bytes).await?;
            // At EOF an empty response carries the number of unskipped entries.
            if page.data.is_empty() && page.arg != 0 && skip != 0 {
                return Err(out_of_range().into());
            }
            ensure!(
                page.arg == 0 || (page.arg == 1 && !page.data.is_empty()),
                protocol("设备目录分页响应异常")
            );
            decode_directory(&page.data, &mut entries)
                .with_context(|| protocol("设备目录响应格式无效"))?;
            if entries.len() >= limit || page.arg == 0 {
                break (entries.len() > limit || page.arg != 0).then(|| offset + limit);
            }
        };
        // Some firmware truncates readdir names. Backup and recursive deletion
        // always request the complete directory, including all frame boundaries.
        let mut seen = std::collections::HashSet::new();
        for item in &entries {
            ensure!(
                seen.insert(&item.name),
                "设备目录 {path} 返回重复名称 {}，固件可能截断了文件名",
                item.name
            );
        }
        entries.truncate(limit);
        Ok((entries, next))
    }

    pub(super) async fn download(&mut self, path: &str, output: &mut impl Write) -> Result<u64> {
        let stat = self.stat(path).await?;
        self.download_file(path, stat, output).await
    }

    pub(super) async fn download_file(
        &mut self,
        path: &str,
        stat: GuestStat,
        output: &mut impl Write,
    ) -> Result<u64> {
        let bytes = path_bytes(path)?;
        ensure!(!stat.directory(), GuestError(-21));
        ensure!(stat.regular(), GuestError(-13));
        let virtual_file = path.starts_with("/proc/");
        let size = u32::try_from(stat.size).context("设备文件超过 32 位偏移范围")?;
        let mut offset = 0u32;
        loop {
            self.share_slot().await?;
            let data = self.exchange(Op::Read, offset, &bytes).await?.data;
            if virtual_file {
                ensure!(
                    data.len() < CAPACITY - HEADER,
                    "动态报告超过单帧，无法保证一致性"
                );
                output.write_all(&data)?;
                return Ok(data.len() as u64);
            }
            ensure!(
                data.len() <= (size - offset) as usize && (!data.is_empty() || size == 0),
                "传输中设备文件长度发生变化"
            );
            output.write_all(&data)?;
            offset += data.len() as u32;
            if offset == size {
                break;
            }
        }
        ensure!(self.stat(path).await? == stat, "传输中设备文件属性发生变化");
        Ok(stat.size)
    }

    // Finish the current frame on cancellation. Only its owner may unlink the
    // exclusive staging file, and only while the original connection is healthy.
    pub(super) async fn upload(
        mut self,
        file: File,
        size: u32,
        dest: &str,
        replace: bool,
    ) -> Result<Self> {
        let dest = dest.to_owned();
        let (reply, wait) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let result = self
                .write_upload(file, size, &dest, replace, || reply.is_closed())
                .await;
            let _ = reply.send(result.map(|_| self));
        });
        wait.await?
    }

    async fn write_upload(
        &mut self,
        mut file: File,
        size: u32,
        dest: &str,
        replace: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<()> {
        let modified = file.metadata()?.modified()?;
        path_bytes(dest)?;
        let (parent, name) = dest.rsplit_once('/').context("上传路径缺少父目录")?;
        ensure!(!name.is_empty(), GuestError(-21));
        match self.stat(dest).await {
            Ok(_) if !replace => return Err(GuestError(-17).into()),
            Ok(s) => ensure!(s.regular(), GuestError(-21)),
            Err(e) if matches!(e.downcast_ref::<GuestError>(), Some(GuestError(-2))) => (),
            Err(e) => return Err(e),
        }
        let directory = if parent.is_empty() { "/" } else { parent };
        ensure!(self.stat(directory).await?.directory(), GuestError(-20));
        // Create an exclusive sibling on the destination filesystem. An
        // uncertain disconnect never causes a replay or destination removal.
        // A validated destination leaves at least one byte for its sibling.
        // Keep the random end even when the usual prefix no longer fits.
        let room = MAX_PATH_BYTES - parent.len() - 1;
        let mut stage = format!(".vlt-{:016x}", getrandom::u64()?);
        stage.drain(..stage.len().saturating_sub(room));
        if stage.eq_ignore_ascii_case(name) {
            stage.replace_range(..1, "_");
        }
        let stage = format!("{parent}/{stage}");
        let mut payload = path_bytes(&stage)?;
        let prefix = payload.len();
        payload.resize(CAPACITY - HEADER, 0);
        let mut offset = 0;
        let mut created = false;
        let result = async {
            loop {
                let n = (payload.len() - prefix).min((size - offset) as usize);
                file.read_exact(&mut payload[prefix..prefix + n])?;
                self.share_slot().await?;
                ensure!(!cancelled(), "上传已取消");
                let reply = self
                    .exchange(Op::Write, offset, &payload[..prefix + n])
                    .await
                    .with_context(|| format!("写入 {dest} 偏移 {offset}"))?;
                created = true;
                offset += n as u32;
                ensure!(reply.arg == offset, protocol("设备写入长度不符"));
                if offset == size {
                    break;
                }
            }
            ensure!(file.read(&mut [0; 1])? == 0, "上传源文件传输期间增长");
            ensure!(
                file.metadata()?.modified()? == modified,
                "上传源文件传输期间被修改"
            );
            ensure!(
                self.stat(&stage).await?.size == u64::from(size),
                "设备暂存文件长度不符"
            );
            ensure!(!cancelled(), "上传已取消");
            self.rename(&stage, dest, replace).await
        }
        .await;
        if let Err(mut err) = result {
            // YAFFS can return EINVAL when the volume fills. Sample before
            // unlinking the staging file, without substituting our own errno.
            if matches!(
                err.downcast_ref::<GuestError>(),
                Some(GuestError(-5 | -22 | -27 | -28))
            ) {
                match self.storage(directory).await {
                    Ok(fs) => {
                        err = err.context(format!(
                            "{directory} 可用 {} B，上传总计 {size} B",
                            fs.available_bytes
                        ));
                    }
                    Err(e) if e.downcast_ref::<GuestError>().is_some() => (),
                    Err(e) => {
                        return Err(err).with_context(|| {
                            format!("检查空间失败 {e:#}，请检查暂存路径 {stage}")
                        });
                    }
                }
            }
            // Only clean up a confirmed staging file on a healthy connection.
            if created && self.link.is_some() {
                if let Err(cleanup) = self.remove(&stage).await {
                    return Err(err)
                        .with_context(|| format!("删除暂存文件 {stage} 失败，{cleanup:#}"));
                }
                return Err(err);
            }
            return Err(err).with_context(|| format!("上传未完成，请检查暂存路径 {stage}"));
        }
        Ok(())
    }

    pub(super) async fn remove(&mut self, path: &str) -> Result<()> {
        self.exchange(Op::Remove, 0, &path_bytes(path)?).await?;
        Ok(())
    }

    pub(super) async fn mkdir(&mut self, path: &str) -> Result<()> {
        self.exchange(Op::Mkdir, 0, &path_bytes(path)?).await?;
        Ok(())
    }
}

pub struct Files<'a>(&'a Session);

// Internal bridge for the MCP offset/limit contract. Other clients use Files::list.
#[cfg(feature = "api")]
pub async fn list_page(
    session: &Session,
    path: &str,
    offset: usize,
    limit: usize,
) -> Result<(Vec<GuestEntry>, Option<usize>)> {
    session.guest().await?.list_page(path, offset, limit).await
}

impl Session {
    pub fn files(&self) -> Files<'_> {
        Files(self)
    }
}
impl Files<'_> {
    pub async fn stat(&self, path: &str) -> Result<GuestStat> {
        self.0.guest().await?.stat(path).await
    }
    pub async fn list(&self, path: &str) -> Result<Vec<GuestEntry>> {
        self.0.guest().await?.list(path).await
    }
    pub async fn mkdir(&self, path: &str) -> Result<()> {
        self.0.guest().await?.mkdir(path).await
    }
    pub async fn rename(&self, src: &str, dest: &str) -> Result<()> {
        self.0.guest().await?.rename(src, dest, false).await
    }
    pub async fn remove(&self, path: &str) -> Result<()> {
        self.0.guest().await?.remove(path).await
    }

    pub async fn get(&self, path: &str, output: &Path) -> Result<u64> {
        let output = std::path::absolute(output)?;
        ensure!(
            !output.try_exists()?,
            ErrorCode::PathAlreadyExists
                .with_message(format!("本地目标已存在 {}", output.display()))
        );
        let mut temp = tempfile::NamedTempFile::new_in(output.parent().context("本地目标无效")?)?;
        let size = self.0.guest().await?.download(path, &mut temp).await?;
        temp.persist_noclobber(output)?;
        Ok(size)
    }

    pub async fn put(&self, input: &Path, dest: &str, replace: bool) -> Result<u64> {
        let file = File::open(input).with_context(|| input.display().to_string())?;
        let meta = file.metadata()?;
        ensure!(
            meta.is_file(),
            ErrorCode::InvalidArgument.with_message("仅支持上传普通文件")
        );
        let size = u32::try_from(meta.len()).context("上传文件超过 32 位偏移范围")?;
        self.0
            .guest()
            .await?
            .upload(file, size, dest, replace)
            .await?;
        Ok(size.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_names_are_byte_bounded() -> Result<()> {
        assert_eq!(path_bytes("/")?, b"/\0");
        assert_eq!(path_bytes("/数据/a b")?, "/数据/a b\0".as_bytes());
        assert_eq!(path_bytes(&format!("/{}", "a".repeat(254)))?.len(), 256);
        for bad in [
            "",
            "a",
            "//",
            "/./x",
            "/a/",
            "/..",
            "/b/../a",
            "/a\0b",
            "/a\nb",
            &format!("/{}", "例".repeat(85)),
        ] {
            assert!(path_bytes(bad).is_err(), "{bad:?}");
        }
        Ok(())
    }

    #[test]
    fn validate_each_directory_page_before_using_its_names() -> Result<()> {
        let mut out = vec![];
        decode_directory("\x04目录\0\x08foo\0".as_bytes(), &mut out)?;
        decode_directory(&[], &mut out)?;
        assert_eq!((out[0].kind, out[0].name.as_str()), (4, "目录"));
        assert_eq!(out[1].kind, 8);
        for bad in [
            b"\x04".as_slice(),
            b"\x08x",
            b"\x08\0",
            b"\x04../x\0",
            b"\x04..\0",
            b"\x04\xff\0",
        ] {
            assert!(decode_directory(bad, &mut out).is_err());
        }
        assert_eq!(out.len(), 2);
        Ok(())
    }
}
