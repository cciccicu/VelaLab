//! Invoke the registered Mirage Connect handler locally. Never return the URL over IPC.
use anyhow::{Result, ensure};

pub(super) fn open(port: u16, addr: &str, key: &str) -> Result<()> {
    ensure!(
        key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()),
        "开发配对信息无效"
    );
    let url = connect_url(port, addr, key);
    launch(&url)
}

fn connect_url(port: u16, addr: &str, key: &str) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("address", &format!("127.0.0.1:{port}"))
        .append_pair("authkey", &key.to_ascii_lowercase())
        .append_pair("mac", &addr.to_ascii_uppercase())
        .finish();
    format!("astrobox://mirage/connect?{query}")
}

#[cfg(windows)]
fn launch(url: &str) -> Result<()> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide: Vec<_> = url.encode_utf16().chain([0]).collect();
    // The NUL-terminated URL remains alive for the synchronous shell call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            wide.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(
        result as isize > 32,
        "无法打开 AstroBox，请检查 URL 协议注册（系统代码 {}）",
        result as isize
    );
    Ok(())
}

#[cfg(not(windows))]
fn launch(url: &str) -> Result<()> {
    use anyhow::Context;
    use std::process::{Command, Stdio};
    let status = Command::new("xdg-open")
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("无法启动 xdg-open")?;
    ensure!(status.success(), "无法打开 AstroBox，请检查 URL 协议注册");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirage_connect_uses_the_local_controller() {
        assert_eq!(
            connect_url(8123, "ab:cd:ef:00:01:02", "AA"),
            "astrobox://mirage/connect?address=127.0.0.1%3A8123&authkey=aa&mac=AB%3ACD%3AEF%3A00%3A01%3A02"
        );
    }
}
