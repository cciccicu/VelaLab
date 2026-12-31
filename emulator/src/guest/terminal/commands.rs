//! Ask the active shell for its own command list. Do not guess the build's
//! Kconfig options, scan the AP at runtime, or try executing the entries.
use super::Session;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct NshCommands {
    pub commands: BTreeSet<String>,
    /// A name can be both an NSH command and a separate built-in app.
    pub apps: BTreeSet<String>,
}

impl Session {
    pub async fn nsh_commands(&self) -> Result<NshCommands> {
        parse(&self.shell("help").await?)
    }
}

fn parse(reply: &[u8]) -> Result<NshCommands> {
    let text = std::str::from_utf8(reply).context("NSH 帮助编码错误")?;
    ensure!(text.ends_with('\n'), "NSH 帮助行不完整");
    let mut lines = text.trim_start().lines();
    let mut header = lines.next().unwrap_or_default().split_ascii_whitespace();
    ensure!(
        header.next() == Some("help")
            && header.next() == Some("usage:")
            && header.next() == Some("help"),
        "无法识别 NSH 帮助列表"
    );
    let mut commands = BTreeSet::new();
    let mut apps = BTreeSet::new();
    let mut in_apps = false;
    for line in lines {
        let row = line.trim();
        if row.is_empty() {
            continue;
        }
        if row == "Builtin Apps:" {
            ensure!(!in_apps, "重复的 NSH 内置应用标题");
            in_apps = true;
            continue;
        }
        // Both streams are captured together. Reject prompts and diagnostics
        // instead of offering words from an error message as commands.
        ensure!(
            line.starts_with([' ', '\t']) && !row.contains([':', '>', '<']),
            "无法识别 NSH 帮助行"
        );
        let group = if in_apps { &mut apps } else { &mut commands };
        for name in row.split_ascii_whitespace() {
            ensure!(name.bytes().all(|c| c.is_ascii_graphic()), "NSH 名称无效");
            group.insert(name.to_owned());
        }
    }
    ensure!(commands.contains("help"), "NSH 帮助中缺少命令列表");
    Ok(NshCommands { commands, apps })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nsh_commands_keep_both_namespaces() -> Result<()> {
        let list = parse(
            b"help usage:  help [-v] [<cmd>]\r\n\r\n    .  [   help   ?\r\n    test\r\nBuiltin Apps:\r\n    sh    test    sh\r\n",
        )?;
        assert_eq!(list.commands.len(), 5);
        assert_eq!(list.apps.len(), 2);
        assert!(list.commands.contains("test") && list.apps.contains("test"));
        assert!(parse(b"help usage: help\n   help echo\n")?.apps.is_empty());
        Ok(())
    }

    #[test]
    fn nsh_commands_reject_diagnostics_prompts_and_incomplete_lines() {
        for text in [
            "",
            "nsh: help: command not found\n",
            "help usage: help\n  echo\n",
            "help usage: help\n   help\n  nsh: command failed\n",
            "help usage: help\n   help\n  nsh> \n",
            "help usage: help\n   help\nBuiltin Apps:\nBuiltin Apps:\n",
            "help usage: help\n   help\n   ech",
            "help usage: help\n   help\n   bad\0data\n",
        ] {
            assert!(parse(text.as_bytes()).is_err(), "{text:?}");
        }
    }

    #[tokio::test]
    #[ignore = "reads help once on a running VELALAB_TEST_DEVICE with Guest Tools and debug enabled"]
    async fn stock_nsh_commands() -> Result<()> {
        let host = crate::Host::new("", "", velalab_paths::instances()?);
        let device = host.device(&std::env::var("VELALAB_TEST_DEVICE")?)?;
        let list = device.session()?.nsh_commands().await?;
        println!("NSH {} {:?}", list.commands.len(), list.commands);
        println!("Builtin Apps {} {:?}", list.apps.len(), list.apps);
        Ok(())
    }
}
