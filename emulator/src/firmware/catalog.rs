//! Release metadata shared by boards that use the same OTA.
//! Board-specific release order belongs to the hardware preset.
use super::{Firmware, QuickAppNote, layout};

pub(crate) const N62_4_8_0: Firmware = Firmware {
    version: "4.8.0",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62-v4.8.0-e2b6a430/mijia.watch.n62_v4.8.0_full_26b986cf.bin",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62CAR_5_3_0: Firmware = Firmware {
    version: "5.3.0",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62car-v5.3.0-65c2f47a/mijia.watch.n62car_v5.3.0_full_a0cd41f4.bin",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62CG_5_4_0: Firmware = Firmware {
    version: "5.4.0",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62cg-v5.4.0-5db870f7/mijia.watch.n62cg_v5.4.0_full_49a84696.bin",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62LTE_4_7_0: Firmware = Firmware {
    version: "4.7.0",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62lte-v4.7.0-9d394a83/mijia.watch.n62lte_v4.7.0_full_87c451e6.bin",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62S_3_111_032: Firmware = Firmware {
    version: "3.111.032",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62s-v3.111.032-76c1801b/mijia.watch.n62s_v3.111.032_full_a9933b68.bin",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62W_2_6_0: Firmware = Firmware {
    version: "2.6.0",
    url: "https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S3_Global_2.6.0/xiaomi-watch-s3_global_2.6.0.zip",
    layout: &layout::N62W,
    quick_app_note: Some(QuickAppNote::NoService),
};

pub(crate) const N66_3_1_32: Firmware = Firmware {
    version: "3.1.32",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66cn-v3.1.32-8f14b979/miwear.watch.n66cn_v3.1.32_full_489f2050.bin",
    layout: &layout::N66,
    quick_app_note: None,
};

pub(crate) const N66_3_1_35: Firmware = Firmware {
    version: "3.1.35",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66nfc-v3.1.35-ae4d18d6/miwear.watch.n66nfc_v3.1.35_full_7e4e76d4.bin",
    layout: &layout::N66,
    quick_app_note: None,
};

pub(crate) const N67_3_1_190: Firmware = Firmware {
    version: "3.1.190",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n67cn-v3.1.190-5a75fc0d/miwear.watch.n67cn_v3.1.190_full_77174e6a.bin",
    layout: &layout::N67,
    quick_app_note: None,
};

pub(crate) const N67GL_2_1_59: Firmware = Firmware {
    version: "2.1.59",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.n67gl-2.1.59/fea38d1b7eea32415cfb34f35dedf84f_upd_miwear.watch.n67gl.bin",
    layout: &layout::N67GL,
    quick_app_note: Some(QuickAppNote::LaunchCrash),
};

pub(crate) const O62_3_201_79: Firmware = Firmware {
    version: "3.201.79",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62-v3.201.79-88e9c536/mijia.watch.o62_v3.201.79_full_f86aa1eb.bin",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O62GL_5_4_2: Firmware = Firmware {
    version: "5.4.2",
    url: "https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S4_Global_5.4.2/xiaomi_watch_s4_global_5.4.2.zip",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O62LTE_3_202_79: Firmware = Firmware {
    version: "3.202.79",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62lte-v3.202.79-48baa0eb/mijia.watch.o62lte_v3.202.79_full_45a9a987.bin",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O62M_3_1_115: Firmware = Firmware {
    version: "3.1.115",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62m-v3.1.115-8b1b0682/mijia.watch.o62m_v3.1.115_full_02222e2c.bin",
    layout: &layout::O62M,
    quick_app_note: None,
};

pub(crate) const O63_3_100_032: Firmware = Firmware {
    version: "3.100.032",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o63-v3.100.032-6e387e1f/miwear.watch.o63_v3.100.032_full_0d9cb699.bin",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O65_3_100_105: Firmware = Firmware {
    version: "3.100.105",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65-v3.100.105-03b57329/miwear.watch.o65_v3.100.105_full_987d7afe.bin",
    layout: &layout::O65,
    quick_app_note: None,
};

pub(crate) const O65M_3_110_078: Firmware = Firmware {
    version: "3.110.078",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.078-7f9ec178/miwear.watch.o65m_v3.110.078_full_5ad78156.bin",
    layout: &layout::O65M,
    quick_app_note: None,
};

pub(crate) const O65M_3_110_075: Firmware = Firmware {
    version: "3.110.075",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.075-b157c90e/miwear.watch.o65m_v3.110.075_full_e71295c4.bin",
    layout: &layout::O65M,
    quick_app_note: None,
};

pub(crate) const O65M_3_110_029: Firmware = Firmware {
    version: "3.110.029",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.029-9bcad5ff/miwear.watch.o65m_v3.110.029_full_d8cd831c.bin",
    layout: &layout::O65M,
    quick_app_note: None,
};

pub(crate) const O66_3_1_33: Firmware = Firmware {
    version: "3.1.33",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66cn-v3.1.33-838d70cc/miwear.watch.o66cn_v3.1.33_full_1426746f.bin",
    layout: &layout::O66,
    quick_app_note: None,
};

pub(crate) const O66NFC_3_1_33: Firmware = Firmware {
    version: "3.1.33",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66nfc-v3.1.33-492e2be8/miwear.watch.o66nfc_v3.1.33_full_1426746f.bin",
    layout: &layout::O66,
    quick_app_note: None,
};

pub(crate) const P62_4_103_055: Firmware = Firmware {
    version: "4.103.055",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62-v4.103.055-34d58218/miwear.watch.p62_v4.103.055_full_477156f2.bin",
    layout: &layout::P62,
    quick_app_note: None,
};

pub(crate) const P62LTE_4_113_071: Firmware = Firmware {
    version: "4.113.071",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62lte-v4.113.071-106618ee/miwear.watch.p62lte_v4.113.071_full_dc75597c.bin",
    layout: &layout::P62,
    quick_app_note: None,
};

pub(crate) const P65_3_100_043: Firmware = Firmware {
    version: "3.100.043",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p65-v3.100.043-5f6695f4/miwear.watch.p65_v3.100.043_full_662aa7db.bin",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P65GL_3_200_085: Firmware = Firmware {
    version: "3.200.085",
    url: "https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/REDMI_Watch_6_Global_3.200.085/redmi_watch_6_global_3.200.085.zip",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P67_3_101_043: Firmware = Firmware {
    version: "3.101.043",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p67cn-v3.101.043-c07896c1/miwear.watch.p67cn_v3.101.043_full_a4ce8564.bin",
    layout: &layout::P67,
    quick_app_note: None,
};

pub(crate) const Q63_4_101_020: Firmware = Firmware {
    version: "4.101.020",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q63-v4.101.020-8b0f3f08/miwear.watch.q63_v4.101.020_full_4eabac72.bin",
    layout: &layout::Q63,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_179: Firmware = Firmware {
    version: "4.100.179",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66cn-v4.100.179-06b04b64/miwear.watch.q66cn_v4.100.179_full_a93678a9.bin",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_211: Firmware = Firmware {
    version: "4.100.211",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66nfc-v4.100.211-4ef26795/miwear.watch.q66nfc_v4.100.211_full_ccb3eabf.bin",
    layout: &layout::Q66,
    quick_app_note: None,
};
