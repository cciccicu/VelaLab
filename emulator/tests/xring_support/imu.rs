//! Sensor SPI wire tests on SSI2. Qtest drives the bus and virtual
//! clock, with no firmware executing. Separate live tests check the
//! original sensor processor's handling of these responses.
use super::Bus;
use anyhow::{Result, ensure};

const SPI: u32 = 0x4c0b0000;

impl Bus {
    async fn set_reg(&mut self, reg: u8, value: u8) -> Result<()> {
        self.exchange(SPI, &[reg, value]).await?;
        Ok(())
    }

    async fn sample_bytes(&mut self, reg: u8, n: usize, dummy: bool) -> Result<Vec<u8>> {
        let prefix = 1 + usize::from(dummy);
        let mut cmd = vec![0; prefix + n];
        cmd[0] = reg | 0x80;
        let rx = self.exchange(SPI, &cmd).await?;
        Ok(rx[prefix..].to_vec())
    }

    async fn check_icm(&mut self) -> Result<()> {
        ensure!(self.sample_bytes(0x75, 1, false).await? == [0x60], "ICM ID");
        self.set_reg(0x21, 0x2b).await?; // +/- 8 g, 25 Hz
        self.set_reg(0x35, 0x40).await?; // record count, little endian
        self.set_reg(0x28, 2).await?;
        self.set_reg(0x1f, 2).await?;
        self.request("clock_step 39999999").await?;
        ensure!(
            self.sample_bytes(0x3d, 2, false).await? == [0, 0],
            "ICM early"
        );
        self.request("clock_step 1").await?;
        ensure!(
            self.sample_bytes(0x3d, 2, false).await? == [1, 0],
            "ICM count"
        );
        ensure!(
            self.sample_bytes(0x3f, 8, false).await? == [0x40, 0, 0, 0, 0, 0, 0x10, 0],
            "ICM accel Z"
        );
        self.set_reg(0x35, 0x30).await?; // byte count, big endian
        self.request("clock_step 80000000").await?;
        ensure!(
            self.sample_bytes(0x3d, 2, false).await? == [0, 16],
            "ICM byte count"
        );
        ensure!(
            self.sample_bytes(0x3f, 8, false).await? == [0x40, 0, 0, 0, 0, 0x10, 0, 0],
            "ICM big endian"
        );
        self.set_reg(0x02, 4).await?;
        ensure!(
            self.sample_bytes(0x3d, 2, false).await? == [0, 0],
            "ICM flush"
        );
        Ok(())
    }

    async fn bmi(&mut self, reg: u8, n: usize) -> Result<Vec<u8>> {
        self.sample_bytes(reg, n, true).await
    }

    async fn bmi_length(&mut self, n: u16) -> Result<()> {
        let count = u16::from_le_bytes(self.bmi(0x24, 2).await?.try_into().unwrap());
        ensure!(count == n, "BMI FIFO length {count} != {n}");
        Ok(())
    }

    async fn check_bmi(&mut self) -> Result<()> {
        ensure!(self.bmi(0, 1).await? == [0x24], "BMI ID");
        self.set_reg(0x49, 0x50).await?;
        self.request("clock_step 10000000").await?;
        self.bmi_length(0).await?;
        self.set_reg(0x7d, 4).await?; // accel at 100 Hz, +/- 8 g
        self.request("clock_step 10000000").await?;
        self.bmi_length(12).await?;
        let time = self.bmi(0x18, 3).await?;
        ensure!(self.bmi(0x26, 2).await? == [0x48, 0], "BMI enable");
        self.bmi_length(12).await?;
        let first = self.bmi(0x26, 6).await?;
        ensure!(
            first[..2] == [0x48, 0] && first[2..5] == time && first[5] == 0x84,
            "BMI configuration replay or timestamp"
        );
        self.bmi_length(7).await?;
        let data = self.bmi(0x26, 12).await?;
        ensure!(
            data[..8] == [0x84, 0, 0, 0, 0, 0, 0x10, 0x44]
                && data[8..11] == time
                && data[11] == 0x80,
            "BMI partial sample replay"
        );
        self.bmi_length(0).await?;
        self.set_reg(0x41, 1).await?;
        self.request("clock_step 10000000").await?;
        let config = self.bmi(0x26, 12).await?;
        ensure!(
            config[..2] == [0x48, 2] && config[5..] == [0x84, 0, 0, 0, 0, 0, 0x20],
            "BMI change range"
        );
        self.set_reg(0x41, 1).await?;
        self.request("clock_step 10000000").await?;
        self.bmi_length(7).await?;
        self.set_reg(0x49, 0x40).await?; // headerless transition discards old data
        self.bmi_length(0).await?;
        self.request("clock_step 10000000").await?;
        self.bmi_length(6).await?;
        ensure!(
            self.bmi(0x26, 8).await? == [0, 0, 0, 0, 0, 0x20, 0, 0x80],
            "BMI headerless"
        );
        self.set_reg(0x49, 0xd0).await?;
        self.set_reg(0x7d, 6).await?; // 100 Hz acceleration and 200 Hz gyro
        self.request("clock_step 10000000").await?;
        let both = self.bmi(0x26, 30).await?;
        ensure!(
            both[0] == 0x48
                && both[5] == 0x88
                && both[12] == 0x48
                && both[17] == 0x8c
                && both[29] == 0x20,
            "BMI mixed ODR"
        );
        self.set_reg(0x7d, 4).await?;
        for (stop, count, skipped, first) in [(1, 2044, 9, 0x48), (0, 2046, 8, 0x84)] {
            self.set_reg(0x49, 0x10).await?;
            self.set_reg(0x7e, 0xb0).await?;
            self.set_reg(0x48, stop).await?;
            self.set_reg(0x49, 0x50).await?;
            self.request("clock_step 3000000000").await?;
            self.bmi_length(count).await?;
            ensure!(self.bmi(0x26, 1).await? == [0x40], "BMI skip");
            self.bmi_length(count).await?;
            let bytes = self.bmi(0x26, 3).await?;
            ensure!(
                bytes == [0x40, skipped, first],
                "BMI overflow {stop}: {bytes:?}"
            );
            self.bmi_length(count - 2).await?;
        }
        self.set_reg(0x7e, 0xb6).await?;
        self.bmi_length(0).await
    }

    pub(super) async fn imu(&mut self, board: &str) -> Result<()> {
        self.write(SPI + 8, 1).await?;
        if board == "o62m" {
            self.check_bmi().await
        } else {
            self.check_icm().await
        }
    }
}
