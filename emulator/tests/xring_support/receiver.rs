//! Bit-reversed GNSS traffic on SSI3.
use super::Bus;
use anyhow::{Context, Result, ensure};

const SPI: u32 = 0x4c0c0000;
const GPIO: u32 = 0x4c060000;

impl Bus {
    async fn transfer(&mut self, cmd: u8, payload: &[u8]) -> Result<Vec<u8>> {
        let bytes: Vec<_> = std::iter::once(&cmd)
            .chain(payload)
            .map(|v| v.reverse_bits())
            .collect();
        let reply = self.exchange(SPI, &bytes).await?;
        Ok(reply[1..].iter().map(|v| v.reverse_bits()).collect())
    }

    async fn status(&mut self, expected: u8) -> Result<()> {
        let got = self.transfer(6, &[0]).await?[0];
        ensure!(
            got == expected,
            "接收器状态期望 {expected:#x}，得到 {got:#x}"
        );
        Ok(())
    }

    async fn configure(&mut self, command: u8, addr: u32, n: u32) -> Result<()> {
        let fields = [addr.to_le_bytes(), n.wrapping_sub(1).to_le_bytes()].concat();
        self.transfer(command, &fields).await?;
        Ok(())
    }

    async fn receive(&mut self, addr: u32, n: u32) -> Result<Vec<u8>> {
        ensure!(n <= 1024, "测试读取越界");
        self.configure(10, addr, n).await?;
        self.status(5).await?;
        let data = self.transfer(129, &vec![0; n as usize]).await?;
        self.status(33).await?;
        Ok(data)
    }

    async fn available(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.receive(8, 4).await?.try_into().unwrap(),
        ))
    }

    async fn query(&mut self) -> Result<()> {
        let request = b"$PAIR021*39\r\n";
        self.configure(12, 0x1000, request.len() as u32).await?;
        self.status(5).await?;
        self.transfer(14, request).await?;
        self.status(33).await
    }

    pub(super) async fn receiver(&mut self, image: &[u8]) -> Result<()> {
        self.write(SPI + 0x1c, 178).await?;
        ensure!(self.read(SPI + 0x1c).await? == 50, "RXFTLR 位宽错误");
        self.write(SPI + 8, 1).await?;
        self.write(GPIO, (1 << 21) | (1 << 14)).await?;
        self.transfer(4, &[]).await?;
        self.status(0).await?;
        self.request("clock_step 710000000").await?;
        self.transfer(4, &[]).await?;
        self.status(1).await?;
        ensure!(self.available().await? == 15, "接收器启动报文长度异常");
        let first = self.receive(0x2000, 6).await?;
        ensure!(self.available().await? == 9, "分段读取丢失报文");
        let last = self.receive(0x2000, 9).await?;
        ensure!(
            [first, last].concat() == b"$PAIR011,1*27\r\n",
            "启动报文错误"
        );
        self.query().await?;
        let size = self.available().await?;
        let response = self.receive(0x2000, size).await?;
        let text = std::str::from_utf8(&response)?;
        let (body, suffix) = text
            .strip_prefix('$')
            .and_then(|s| s.split_once('*'))
            .context("接收器应答格式错误")?;
        let check = body.bytes().fold(0u8, |a, b| a ^ b);
        let id = body.strip_prefix("PAIR021,").context("不是版本应答")?;
        ensure!(
            suffix == format!("{check:02X}\r\n")
                && id.starts_with("AG3335M_V")
                && memchr::memmem::find(image, format!("{id}\0").as_bytes()).is_some(),
            "版本和只读接收器程序不符"
        );
        self.request("clock_step 1000000000").await?;
        let n = self.available().await?;
        let data = String::from_utf8(self.receive(0x2000, n).await?)?;
        ensure!(
            data.contains(",V,") && data.contains(",0,00,99.9"),
            "缺省应无定位"
        );

        // Reject an overlong status read, u32 wrap, an empty RX FIFO,
        // an oversized TX frame, an unknown register and a wrong direction.
        for (cmd, addr, n) in [
            (10, 4, 5),
            (10, 8, 0),
            (10, 0x2000, 1),
            (12, 0x1000, 1025),
            (10, 0x3456, 4),
        ] {
            self.transfer(4, &[]).await?;
            self.configure(cmd, addr, n).await?;
            self.status(8).await?;
        }
        self.transfer(4, &[]).await?;
        self.configure(10, 8, 4).await?;
        self.transfer(14, &[0; 4]).await?;
        self.status(8).await?;
        self.transfer(4, &[]).await?;
        self.query().await?;
        self.write(GPIO + 8, 1 << 14).await?;
        self.status(0).await?;
        self.write(GPIO, 1 << 14).await?;
        self.request("clock_step 710000000").await?;
        self.transfer(4, &[]).await?;
        ensure!(self.available().await? == 15, "复位没有清空未读应答");
        Ok(())
    }
}
