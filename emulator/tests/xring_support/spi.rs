//! Bus-only tests on an overlay. The following CLI test boots the same
//! unmodified instance under TCG. Qtest does not execute guest firmware.
use anyhow::{Context, Result, ensure};
use std::{env, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{ChildStdin, ChildStdout, Command},
    time::timeout,
};

#[path = "imu.rs"]
mod imu;
#[path = "receiver.rs"]
mod receiver;

struct Bus {
    tx: ChildStdin,
    rx: Lines<BufReader<ChildStdout>>,
}

impl Bus {
    async fn request(&mut self, command: &str) -> Result<String> {
        self.tx.write_all(command.as_bytes()).await?;
        self.tx.write_all(b"\n").await?;
        let line = self.rx.next_line().await?.context("qtest 通道已断开")?;
        ensure!(line.starts_with("OK"), "{command} 失败 {line}");
        Ok(line)
    }

    async fn write(&mut self, addr: u32, value: u32) -> Result<()> {
        self.request(&format!("writel {addr:#x} {value:#x}"))
            .await?;
        Ok(())
    }

    async fn read(&mut self, addr: u32) -> Result<u32> {
        let out = self.request(&format!("readl {addr:#x}")).await?;
        Ok(u32::from_str_radix(
            out.strip_prefix("OK 0x").context("qtest 读响应格式")?,
            16,
        )?)
    }

    async fn exchange(&mut self, spi: u32, bytes: &[u8]) -> Result<Vec<u8>> {
        self.write(spi + 0x10, 1).await?;
        let mut reply = Vec::with_capacity(bytes.len());
        for v in bytes {
            self.write(spi + 0x60, u32::from(*v)).await?;
            reply.push(u8::try_from(self.read(spi + 0x60).await?)?);
        }
        self.write(spi + 0x10, 0).await?;
        Ok(reply)
    }
}

pub fn verify(path: &Path, board: &str) -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let qemu = env::var_os("VELALAB_QEMU").context("缺少 VELALAB_QEMU")?;
            let mut child = Command::new(qemu)
                .current_dir(path)
                .kill_on_drop(true)
                .args([
                    "-machine",
                    &format!("xring-t1,profile={board}"),
                    "-accel",
                    "qtest",
                    "-qtest",
                    "stdio",
                    "-nodefaults",
                    "-display",
                    "none",
                    "-kernel",
                    "vela_ap.bin",
                    "-bios",
                    "vela_tee.bin",
                    "-drive",
                    "if=sd,index=0,format=raw,snapshot=on,file=emmc.img",
                    "-drive",
                    "if=none,id=xring-nvram,format=raw,snapshot=on,file=xring.nvram",
                    "-drive",
                    "if=none,id=xring-gnss,format=raw,readonly=on,file=xring-gnss.bin",
                    "-drive",
                    "if=none,id=xring-touch,format=raw,readonly=on,file=xring-touch.bin",
                    "-drive",
                    "if=none,id=xring-nfc,format=raw,readonly=on,file=xring-nfc.bin",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(std::fs::File::create(path.join("spi-qtest.log"))?)
                .spawn()
                .context("启动 SPI qtest")?;
            let mut bus = Bus {
                tx: child.stdin.take().unwrap(),
                rx: BufReader::new(child.stdout.take().unwrap()).lines(),
            };
            let image = std::fs::read(path.join("xring-gnss.bin"))?;
            let result = timeout(Duration::from_secs(30), async {
                bus.receiver(&image).await.context("GNSS")?;
                bus.imu(board).await.context("IMU")
            })
            .await;
            child.kill().await.context("结束 SPI qtest")?;
            result
                .context("SPI qtest 超时")?
                .with_context(|| format!("{board} SPI 总线自测"))
        })
}
