//! Release metadata shared by boards that use the same OTA.
//! Board-specific release order belongs to the hardware preset.
use super::{Firmware, QuickAppNote, layout};

pub(crate) const N62_4_8_0: Firmware = Firmware {
    version: "4.8.0",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62-v4.8.0-e2b6a430/mijia.watch.n62_v4.8.0_full_26b986cf.bin",
    bytes: 133_878_185,
    sha256: "26b986cfcd8c4b2cd85aeacb0572defb1e38e9eee68c31d82c112150c8f86e8d",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62CAR_5_3_0: Firmware = Firmware {
    version: "5.3.0",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62car-v5.3.0-65c2f47a/mijia.watch.n62car_v5.3.0_full_a0cd41f4.bin",
    bytes: 150_820_225,
    sha256: "a0cd41f486167e5f4791e6f4b45a897b356bd67b4fabeb76fd04dceee060281a",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62CG_5_4_0: Firmware = Firmware {
    version: "5.4.0",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62cg-v5.4.0-5db870f7/mijia.watch.n62cg_v5.4.0_full_49a84696.bin",
    bytes: 150_835_258,
    sha256: "49a846968fcf3b9dab105ed047f91d3eac75e196eebd769ea471fbe227894e76",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62LTE_4_7_0: Firmware = Firmware {
    version: "4.7.0",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62lte-v4.7.0-9d394a83/mijia.watch.n62lte_v4.7.0_full_87c451e6.bin",
    bytes: 149_931_067,
    sha256: "87c451e61100c2ef92b24e91a897867cab6bcd0d1d9df929c9c13100f1cd6e95",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62S_3_111_032: Firmware = Firmware {
    version: "3.111.032",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.n62s-v3.111.032-76c1801b/mijia.watch.n62s_v3.111.032_full_a9933b68.bin",
    bytes: 171_446_968,
    sha256: "a9933b6882bc56fd491cd947024efb1e5b16eb24ca68e660566e169cf5297c4b",
    layout: &layout::N62,
    quick_app_note: None,
};

pub(crate) const N62W_2_6_0: Firmware = Firmware {
    version: "2.6.0",
    url: "https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S3_Global_2.6.0/xiaomi-watch-s3_global_2.6.0.zip",
    bytes: 104_883_676,
    sha256: "6c364148207feee717bd4f2c86e75387a2515a2441c1cb24be55ace35e515550",
    layout: &layout::N62W,
    quick_app_note: Some(QuickAppNote::NoService),
};

pub(crate) const N66_3_1_32: Firmware = Firmware {
    version: "3.1.32",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66cn-v3.1.32-8f14b979/miwear.watch.n66cn_v3.1.32_full_489f2050.bin",
    bytes: 44_018_868,
    sha256: "489f20502ae2ee371d06aac055a934ca9e1d9a0dd84ae4804409a8dc4eebc0ec",
    layout: &layout::CLASSIC_V8,
    quick_app_note: None,
};

pub(crate) const N66_3_1_35: Firmware = Firmware {
    version: "3.1.35",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n66nfc-v3.1.35-ae4d18d6/miwear.watch.n66nfc_v3.1.35_full_7e4e76d4.bin",
    bytes: 44_020_365,
    sha256: "7e4e76d4b5b055eb0131698224ea65079de1e6bdcfe97fc07e94a67cc5632ebe",
    layout: &layout::CLASSIC_V8,
    quick_app_note: None,
};

pub(crate) const N67_3_1_190: Firmware = Firmware {
    version: "3.1.190",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.n67cn-v3.1.190-5a75fc0d/miwear.watch.n67cn_v3.1.190_full_77174e6a.bin",
    bytes: 50_330_500,
    sha256: "77174e6a39987ba6820796c3a20987c02fd3853fda0b85560bd5bddfad22deb4",
    layout: &layout::N67,
    quick_app_note: None,
};

pub(crate) const N67GL_2_1_59: Firmware = Firmware {
    version: "2.1.59",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.n67gl-2.1.59/fea38d1b7eea32415cfb34f35dedf84f_upd_miwear.watch.n67gl.bin",
    bytes: 52_187_681,
    sha256: "9017b45490b9f904494b120bf25441bbb034b83cdfbc3baafcd3132c729ae976",
    layout: &layout::CLASSIC_V8,
    quick_app_note: Some(QuickAppNote::LaunchCrash),
};

pub(crate) const O62_3_201_79: Firmware = Firmware {
    version: "3.201.79",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62-v3.201.79-88e9c536/mijia.watch.o62_v3.201.79_full_f86aa1eb.bin",
    bytes: 197_966_092,
    sha256: "f86aa1eb53c7305cfc8907f86a0df76ef7a9b37f364b73e1cdc71dddc538f557",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O62GL_5_4_2: Firmware = Firmware {
    version: "5.4.2",
    url: "https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/Xiaomi_Watch_S4_Global_5.4.2/xiaomi_watch_s4_global_5.4.2.zip",
    bytes: 183_166_124,
    sha256: "e7f01d111f3283591c445abfb4e8b48209b9cf470a22ba76b62abe6123b764cd",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O62LTE_3_202_79: Firmware = Firmware {
    version: "3.202.79",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62lte-v3.202.79-48baa0eb/mijia.watch.o62lte_v3.202.79_full_45a9a987.bin",
    bytes: 199_385_001,
    sha256: "45a9a987bc501b8851fc6668901d1bc07a1d2b80c61d82213020a3e62968b437",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O62M_3_1_115: Firmware = Firmware {
    version: "3.1.115",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-mijia.watch.o62m-v3.1.115-8b1b0682/mijia.watch.o62m_v3.1.115_full_02222e2c.bin",
    bytes: 213_521_162,
    sha256: "02222e2c88d7332e8d1624cd666072f4e974370f769542db4cfc4f5960be240f",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O63_3_100_032: Firmware = Firmware {
    version: "3.100.032",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o63-v3.100.032-6e387e1f/miwear.watch.o63_v3.100.032_full_0d9cb699.bin",
    bytes: 221_459_463,
    sha256: "0d9cb699f49f9f254b7d685c462793c8e2a75562b92801a8e9fd3caea3b765e3",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O65_3_100_105: Firmware = Firmware {
    version: "3.100.105",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65-v3.100.105-03b57329/miwear.watch.o65_v3.100.105_full_987d7afe.bin",
    bytes: 104_371_893,
    sha256: "987d7afed0b598f48040d16921574eed16cc7726aabfdcfc62d5cab2061b2063",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O65M_3_110_078: Firmware = Firmware {
    version: "3.110.078",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.078-7f9ec178/miwear.watch.o65m_v3.110.078_full_5ad78156.bin",
    bytes: 182_584_343,
    sha256: "5ad781562380974ce79df192ae01f86af52cccc1d36c5d15fb1484bd7372c0ed",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O65M_3_110_075: Firmware = Firmware {
    version: "3.110.075",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.075-b157c90e/miwear.watch.o65m_v3.110.075_full_e71295c4.bin",
    bytes: 182_580_577,
    sha256: "e71295c4a7469c22ea81c165be79f39fcb4f68225bc4b963cecee8f305a6427e",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O65M_3_110_029: Firmware = Firmware {
    version: "3.110.029",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o65m-v3.110.029-9bcad5ff/miwear.watch.o65m_v3.110.029_full_d8cd831c.bin",
    bytes: 180_090_348,
    sha256: "d8cd831c63e508829f1ed6e074a71bee61bb4db96513b2ce5d15cf9161d5ed81",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O66_3_1_33: Firmware = Firmware {
    version: "3.1.33",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66cn-v3.1.33-838d70cc/miwear.watch.o66cn_v3.1.33_full_1426746f.bin",
    bytes: 54_396_985,
    sha256: "1426746fd27162496363d7a80b1a7b0ff803db71a719089f9de9c66ec75c1b2f",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O66NFC_3_1_33: Firmware = Firmware {
    version: "3.1.33",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.o66nfc-v3.1.33-492e2be8/miwear.watch.o66nfc_v3.1.33_full_1426746f.bin",
    bytes: 54_396_985,
    sha256: "1426746fd27162496363d7a80b1a7b0ff803db71a719089f9de9c66ec75c1b2f",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const P62_4_103_055: Firmware = Firmware {
    version: "4.103.055",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62-v4.103.055-34d58218/miwear.watch.p62_v4.103.055_full_477156f2.bin",
    bytes: 307_007_471,
    sha256: "477156f29cd4a3ab54fb29c36cf5c25ee79c5bf57210ab6cdb34f6f84ffd538c",
    layout: &layout::P62,
    quick_app_note: None,
};

pub(crate) const P62LTE_4_113_071: Firmware = Firmware {
    version: "4.113.071",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p62lte-v4.113.071-106618ee/miwear.watch.p62lte_v4.113.071_full_dc75597c.bin",
    bytes: 310_347_744,
    sha256: "dc75597ccf6b6d920d2b182bc726f5d48eb08a7000329a9eb80230d03d9e51c3",
    layout: &layout::P62,
    quick_app_note: None,
};

pub(crate) const P65_3_100_043: Firmware = Firmware {
    version: "3.100.043",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p65-v3.100.043-5f6695f4/miwear.watch.p65_v3.100.043_full_662aa7db.bin",
    bytes: 120_039_968,
    sha256: "662aa7db5dd7ec98c4b7da0f7bec3066478ff45563c57b4cf3f16a2558cbc987",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P65GL_3_200_085: Firmware = Firmware {
    version: "3.200.085",
    url: "https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases/download/REDMI_Watch_6_Global_3.200.085/redmi_watch_6_global_3.200.085.zip",
    bytes: 108_157_057,
    sha256: "a764975d15c43d61645dd4ea485dfb3a95b6f08975e79d333b43edd5fb460df3",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P67_3_101_043: Firmware = Firmware {
    version: "3.101.043",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.p67cn-v3.101.043-c07896c1/miwear.watch.p67cn_v3.101.043_full_a4ce8564.bin",
    bytes: 90_739_541,
    sha256: "a4ce8564778624f8287ea91015867dc1725b649fbc10f2c4fa4b6813af7bc4d9",
    layout: &layout::P67,
    quick_app_note: None,
};

pub(crate) const Q63_4_101_020: Firmware = Firmware {
    version: "4.101.020",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q63-v4.101.020-8b0f3f08/miwear.watch.q63_v4.101.020_full_4eabac72.bin",
    bytes: 381_398_826,
    sha256: "4eabac7217a24fce2b43aa10fd3ae10e1f4c516e557f64f585c97e0c58f02570",
    layout: &layout::Q63,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_179: Firmware = Firmware {
    version: "4.100.179",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66cn-v4.100.179-06b04b64/miwear.watch.q66cn_v4.100.179_full_a93678a9.bin",
    bytes: 66_683_899,
    sha256: "a93678a9bfff68dfa36fe3ff59f8ae2c4040156c75d7559bd3fe2ab2e90ac951",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_211: Firmware = Firmware {
    version: "4.100.211",
    url: "https://github.com/hrk666666/firmware-archives-public/releases/download/firmware-miwear.watch.q66nfc-v4.100.211-4ef26795/miwear.watch.q66nfc_v4.100.211_full_ccb3eabf.bin",
    bytes: 66_960_050,
    sha256: "ccb3eabf9de3745fcc8f81e2d7fc2251e8974df9119406b00e5b28fb528830b2",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_139: Firmware = Firmware {
    version: "4.100.139",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66cn-v4.100.139-f4d62585/miwear.watch.q66cn_v4.100.139_full_a02b7af5.bin",
    bytes: 66_701_577,
    sha256: "a02b7af5959e1bb98d35a5b98dca075dd0aa8a4e02ebe00b8d6f7ec1fe9a1c16",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_155: Firmware = Firmware {
    version: "4.100.155",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66tc-v4.100.155-a874a06d/miwear.watch.q66tc_v4.100.155_full_f1c824fe.bin",
    bytes: 66_712_457,
    sha256: "f1c824fef81d8c3b23db7ea6bb5eeb39ae3b480453b2fb2783ef96d704d0437f",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_177: Firmware = Firmware {
    version: "4.100.177",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66nfc-v4.100.177-7ff2a170/miwear.watch.q66nfc_v4.100.177_full_6fc21448.bin",
    bytes: 66_683_957,
    sha256: "6fc21448c6a382191b9ec2c5be444bc2b9c0a578ca4b3331f443210b2e37d06b",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_188: Firmware = Firmware {
    version: "4.100.188",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66tc-v4.100.188-09eb8437/miwear.watch.q66tc_v4.100.188_full_a763dd72.bin",
    bytes: 66_914_732,
    sha256: "a763dd721183f366d8b64d1e3a410b64674d1e864df09a7f9da3225108259718",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_215: Firmware = Firmware {
    version: "4.100.215",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66cn-v4.100.215-382e2833/miwear.watch.q66cn_v4.100.215_full_6c340dca.bin",
    bytes: 66_959_990,
    sha256: "6c340dca35b3b09ba12a4f1825684c07450189f64bbe41b03334fa19f4cf9269",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const Q66_4_100_230: Firmware = Firmware {
    version: "4.100.230",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q66ys-v4.100.230-2cf807df/miwear.watch.q66ys_v4.100.230_full_8935222e.bin",
    bytes: 73_546_641,
    sha256: "8935222ef318c79dcb9138876cdd5c3cee52cf0830de5087d1fa1e34b918fc54",
    layout: &layout::Q66,
    quick_app_note: None,
};

pub(crate) const P67_3_101_021: Firmware = Firmware {
    version: "3.101.021",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v3.101.021-6082c05a/miwear.watch.p67cn_v3.101.021_full_5b17ada0.bin",
    bytes: 90_294_663,
    sha256: "5b17ada0842d2773694935cd1ead018d8ed38afc27dbff51b5062260cd98c0eb",
    layout: &layout::P67,
    quick_app_note: None,
};

pub(crate) const P67_3_101_028: Firmware = Firmware {
    version: "3.101.028",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v3.101.028-9c98875c/miwear.watch.p67cn_v3.101.028_full_6534235d.bin",
    bytes: 90_342_346,
    sha256: "6534235d895ffd36adf57e5fde88110c51445439315e4c751a52a44e75251784",
    layout: &layout::P67,
    quick_app_note: None,
};

pub(crate) const P67_3_101_036: Firmware = Firmware {
    version: "3.101.036",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v3.101.036-79e00a4f/miwear.watch.p67cn_v3.101.036_full_17a1ea48.bin",
    bytes: 90_342_166,
    sha256: "17a1ea48d58117c50223faf36ecc66bd0d42828495ef9a219e84ef3168e11f71",
    layout: &layout::P67,
    quick_app_note: None,
};

pub(crate) const O66_3_1_16: Firmware = Firmware {
    version: "3.1.16",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o66cn-v3.1.16-4d3fd107/miwear.watch.o66cn_v3.1.16_full_435fd32b.bin",
    bytes: 54_317_859,
    sha256: "435fd32b5a23e4ed81f712a7047fdcd4a4577fdfffa7a9f38e0d8bac7a6470d9",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O66_3_1_23: Firmware = Firmware {
    version: "3.1.23",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o66cn-v3.1.23-45483b24/miwear.watch.o66cn_v3.1.23_full_1a1bc068.bin",
    bytes: 54_389_730,
    sha256: "1a1bc068db451d136c533aae5ba4998af6cbe4fa5938f97330672baf801d99f2",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O66_3_1_26: Firmware = Firmware {
    version: "3.1.26",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o66cn-v3.1.26-96e07763/miwear.watch.o66cn_v3.1.26_full_d4e61778.bin",
    bytes: 54_398_028,
    sha256: "d4e61778eee0b051fc599c3f7adb79b2d087c1636109a386fe18ec28d206f4e5",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O66_3_1_28: Firmware = Firmware {
    version: "3.1.28",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o66cn-v3.1.28-fd7e95cf/miwear.watch.o66cn_v3.1.28_full_03ac3e2b.bin",
    bytes: 54_396_577,
    sha256: "03ac3e2b832596ebdd6563e81c7a02bfa46161e15e31109bd1a697946142034b",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const N66_3_1_17: Firmware = Firmware {
    version: "3.1.17",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n66cn-v3.1.17-f83d72b8/miwear.watch.n66cn_v3.1.17_full_38d1681e.bin",
    bytes: 44_004_114,
    sha256: "38d1681ec71b39acfdff9181fc9cc3aa5513a052ae1c17c550fc6b5d725bf711",
    layout: &layout::CLASSIC_V8,
    quick_app_note: None,
};

pub(crate) const N67_3_1_171: Firmware = Firmware {
    version: "3.1.171",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n67cn-v3.1.171-13f7a366/miwear.watch.n67cn_v3.1.171_full_01591845.bin",
    bytes: 50_301_988,
    sha256: "01591845f76e7ec83f20f454fc8de89ae0c583131400dd5956a2de5030cc1c4e",
    layout: &layout::N67,
    quick_app_note: None,
};

pub(crate) const N67_3_1_175: Firmware = Firmware {
    version: "3.1.175",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n67cn-v3.1.175-de407e08/miwear.watch.n67cn_v3.1.175_full_a8274e4c.bin",
    bytes: 50_302_103,
    sha256: "a8274e4cb29c427e020d08b7be109478750fb883498fd4bab0aad2064ef7131c",
    layout: &layout::N67,
    quick_app_note: None,
};

pub(crate) const N67_3_1_187: Firmware = Firmware {
    version: "3.1.187",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n67cn-v3.1.187-4e4231b0/miwear.watch.n67cn_v3.1.187_full_6d33afe2.bin",
    bytes: 50_328_021,
    sha256: "6d33afe200897d6c307f98738176d95c55e86ca568c4a4fb8d8f653c43924cd2",
    layout: &layout::N67,
    quick_app_note: None,
};

pub(crate) const O65_3_100_038: Firmware = Firmware {
    version: "3.100.038",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o65-v3.100.038-325839d0/miwear.watch.o65_v3.100.038_full_b1ade336.bin",
    bytes: 101_857_654,
    sha256: "b1ade3368a4fee31bb9735e6a6e9f26aa87872e0bccacbd9a4d871208c2ace8a",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O65_3_100_096: Firmware = Firmware {
    version: "3.100.096",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o65-v3.100.096-27aa6a68/miwear.watch.o65_v3.100.096_full_04471489.bin",
    bytes: 104_370_416,
    sha256: "0447148904532256cf75e161e3e3139d47d4f34bfb669d5ce879831f6debec71",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O65_3_100_102: Firmware = Firmware {
    version: "3.100.102",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o65-v3.100.102-80af66f2/miwear.watch.o65_v3.100.102_full_ba16af3e.bin",
    bytes: 104_373_426,
    sha256: "ba16af3e97db3dc5bb4f6ad5f5f3dd99aad643ed0ee2d9c098b95d32b6dc16c1",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const O62_3_101_47: Firmware = Firmware {
    version: "3.101.47",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-mijia.watch.o62-v3.101.47-51697781/mijia.watch.o62_v3.101.47_full_b0ac4b75.bin",
    bytes: 191_143_002,
    sha256: "b0ac4b75faa287f9b8cb6e77f9ffa5f16c54b403f272e1ebff0acfbdf5fa3878",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O62LTE_3_102_47: Firmware = Firmware {
    version: "3.102.47",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-mijia.watch.o62lte-v3.102.47-a018ab1f/mijia.watch.o62lte_v3.102.47_full_7d80f0da.bin",
    bytes: 192_562_119,
    sha256: "7d80f0da8bb14514022536e7335809a652492f55e7419071b107a981bd456613",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const O63_3_100_006: Firmware = Firmware {
    version: "3.100.006",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.o63-v3.100.006-28765c28/miwear.watch.o63_v3.100.006_full_acc1e8b0.bin",
    bytes: 214_594_049,
    sha256: "acc1e8b096059e25e65761e200d2f4d0ff821388766434861926384d480a0a7e",
    layout: &layout::O62,
    quick_app_note: None,
};

pub(crate) const Q63_4_101_026: Firmware = Firmware {
    version: "4.101.026",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q63-v4.101.026-b9792a93/miwear.watch.q63_v4.101.026_full_5cbe8fcf.bin",
    bytes: 381_398_767,
    sha256: "5cbe8fcf0053966c6d4129e8f1c9143c7d233ae5d5447d9ef5f74ef0dac97a4f",
    layout: &layout::Q63,
    quick_app_note: None,
};

pub(crate) const Q63_4_101_038: Firmware = Firmware {
    version: "4.101.038",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q63-v4.101.038-88f68fc2/miwear.watch.q63_v4.101.038_full_a6337948.bin",
    bytes: 381_331_984,
    sha256: "a63379481cac5fb47532c695db75e54467e0a445152eaf1043b488ccc2bf2220",
    layout: &layout::Q63,
    quick_app_note: None,
};

pub(crate) const P65_3_1_209: Firmware = Firmware {
    version: "3.1.209",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.1.209-866785ba/miwear.watch.p65_v3.1.209_full_a46d53d6.bin",
    bytes: 111_869_884,
    sha256: "a46d53d6f45449a835685d51753735b62c158b733fc904f5826d5aaa0d4475ce",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P65_3_1_221: Firmware = Firmware {
    version: "3.1.221",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.1.221-355d89d3/miwear.watch.p65_v3.1.221_full_b54044c3.bin",
    bytes: 111_873_543,
    sha256: "b54044c3bc5da403a2e06ad76b35333e1cdf2ca0cdbdcf7e5410bb80db962649",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P65_3_1_225: Firmware = Firmware {
    version: "3.1.225",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.1.225-71c2f10e/miwear.watch.p65_v3.1.225_full_cec69aca.bin",
    bytes: 111_872_475,
    sha256: "cec69acae51bdf7e71ad4d4978846518f156ee79cfe89baec6d9ff6624b9f359",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P65_3_100_023: Firmware = Firmware {
    version: "3.100.023",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.100.023-c44ca3c9/miwear.watch.p65_v3.100.023_full_bcbffc95.bin",
    bytes: 121_136_934,
    sha256: "bcbffc95f7438fafecc1ff7a04654cddc2058167116e3173ae94972c70be9b6c",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P65_3_100_031: Firmware = Firmware {
    version: "3.100.031",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.100.031-8b23c927/miwear.watch.p65_v3.100.031_full_29136140.bin",
    bytes: 120_043_876,
    sha256: "29136140c15c9493b496795e4eb9beda8a9b40d010f7ae31c5fcd0d9237530a8",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P65_3_100_039: Firmware = Firmware {
    version: "3.100.039",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p65-v3.100.039-6e40f1ad/miwear.watch.p65_v3.100.039_full_3036eae1.bin",
    bytes: 120_041_001,
    sha256: "3036eae133d30bb0e24811ca52468511bf3a8afa339846b2206d7c8f2d6616d8",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P65GL_3_200_087: Firmware = Firmware {
    version: "3.200.087",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.p65gl-3.200.087/8a0e4eb8916bf66db0fc496f98e178f9_upd_miwear.watch.p65gl.bin",
    bytes: 108_116_134,
    sha256: "9300a33517a18c96ff54abec7f488fa6fe05824556ae3d4e1bc7db3abc93b42f",
    layout: &layout::P65,
    quick_app_note: None,
};

pub(crate) const P67_4_103_053: Firmware = Firmware {
    version: "4.103.053",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v4.103.053-48749a58/miwear.watch.p67cn_v4.103.053_full_4df172ed.bin",
    bytes: 111_771_847,
    sha256: "4df172ed28cd7b9b9a558eec3d5de868691b23fe5e0e08f6cac8fc9aa3e29071",
    layout: &layout::P67_4_NO_BL2,
    quick_app_note: None,
};

pub(crate) const P67_4_103_060: Firmware = Firmware {
    version: "4.103.060",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67cn-v4.103.060-7d687efe/miwear.watch.p67cn_v4.103.060_full_722993fb.bin",
    bytes: 111_812_378,
    sha256: "722993fbfdef2fe96456fe026ca8a28310a4c701f9a3e6e0e63498fdf6f1e603",
    layout: &layout::P67_4,
    quick_app_note: None,
};

pub(crate) const P62_4_103_084: Firmware = Firmware {
    version: "4.103.084",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v4.103.084-f274fa0d/miwear.watch.p62_v4.103.084_full_b0978f9b.bin",
    bytes: 307_412_445,
    sha256: "b0978f9b24a89e8343c9df8545a094620c674fabb7019248fb11507f602630a0",
    layout: &layout::P62,
    quick_app_note: None,
};

pub(crate) const P62LTE_4_113_084: Firmware = Firmware {
    version: "4.113.084",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v4.113.084-8c25c071/miwear.watch.p62lte_v4.113.084_full_e6b2d0dd.bin",
    bytes: 310_642_416,
    sha256: "e6b2d0dd3d4d229a95e4a52f953777e1f6ab62924195e49be0aceae04b939f79",
    layout: &layout::P62,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const O63W_3_2_76: Firmware = Firmware {
    version: "3.2.76",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o63w-3.2.76/18943ca1b0850e641cdbb410352ec2b9_upd_miwear.watch.o63w.bin",
    bytes: 223_786_176,
    sha256: "48c0c9ed4506267c16de40ebc0820428e2d5474c4f2831ce7779fcaf1793122d",
    layout: &layout::O62,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const Q63GL_4_201_050: Firmware = Firmware {
    version: "4.201.050",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q63gl-4.201.050/0b50ad53c2d389608acd407c1e521848_upd_miwear.watch.q63gl.bin",
    bytes: 384_465_709,
    sha256: "521f0c96b3fa6858d33152c5864c81a28377230d985eab5a080bbeb84679f25c",
    layout: &layout::Q63GL,
    quick_app_note: None,
};

pub(crate) const P62_3_101_044: Firmware = Firmware {
    version: "3.101.044",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v3.101.044-47615f87/miwear.watch.p62_v3.101.044_full_1547eec7.bin",
    bytes: 276_422_965,
    sha256: "1547eec7307f30236c8a6b972e57cc8440538fd6c51778b08ddacbd98966fe96",
    layout: &layout::P62_3,
    quick_app_note: None,
};

pub(crate) const P62_3_101_038: Firmware = Firmware {
    version: "3.101.038",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v3.101.038-61e5738f/miwear.watch.p62_v3.101.038_full_3e1bc020.bin",
    bytes: 276_400_485,
    sha256: "3e1bc02090a98205cc90e9c835e3273ba9cb2fffad01f864a7308b08565450d8",
    layout: &layout::P62_3,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const P62G_3_222_007: Firmware = Firmware {
    version: "3.222.007",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.p62g-3.222.007/7f4cdb2bcc3462af203a2dee2e2381f5_upd_miwear.watch.p62g.bin",
    bytes: 278_296_411,
    sha256: "fb04bf9e6006cdac46ec208004d480c06a0090928f62aa87518a34493e6e00e5",
    layout: &layout::P62_3,
    quick_app_note: None,
};

pub(crate) const P62LTE_3_111_044: Firmware = Firmware {
    version: "3.111.044",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v3.111.044-40b0102e/miwear.watch.p62lte_v3.111.044_full_4bc5da4b.bin",
    bytes: 279_304_488,
    sha256: "4bc5da4b966e159bf847dd72f2b1a11903688f961c66ca12019a58b845ddd9a2",
    layout: &layout::P62_3,
    quick_app_note: None,
};

pub(crate) const P62LTE_3_111_038: Firmware = Firmware {
    version: "3.111.038",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v3.111.038-e149e54a/miwear.watch.p62lte_v3.111.038_full_fd052fd1.bin",
    bytes: 279_285_789,
    sha256: "fd052fd12346312a1813081c05dce37d1ec660f869e3d59e7cc8fc5054445f6f",
    layout: &layout::P62_3,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const Q66GL_4_200_086: Firmware = Firmware {
    version: "4.200.086",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.q66gl-4.200.086/6bc06240f5dea0b04c7c2815d7954e7f_upd_miwear.watch.q66gl.bin",
    bytes: 66_574_955,
    sha256: "9b9c9726961d972eae394c8d4d92229d87dd0da6a05021546040846ca00681eb",
    layout: &layout::Q66,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const O65W_2_2_111: Firmware = Firmware {
    version: "2.2.111",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o65w-2.2.111/bf83e3c8b4ee4519c7e3889e1bb59d0a_upd_miwear.watch.o65w.bin",
    bytes: 92_224_260,
    sha256: "fea6a21d71c4575e8a89dd986d3491819dc53cc166390f94c15b454a32c578d6",
    layout: &layout::CLASSIC_V9,
    quick_app_note: Some(QuickAppNote::NoService),
};

#[cfg(velalab_device_lab)]
pub(crate) const N66GL_2_3_98: Firmware = Firmware {
    version: "2.3.98",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.n66gl-v2.3.98-c294afb6/miwear.watch.n66gl_v2.3.98_full_08dc7929.bin",
    bytes: 43_410_024,
    sha256: "08dc79298923afc8e8c29690f86a36054283a7862253268059e7302c115663a0",
    layout: &layout::CLASSIC_V8,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const O66GL_3_2_7: Firmware = Firmware {
    version: "3.2.7",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.o66gl-3.2.7/9ad0c977acd5c3e057846d82ac599126_upd_miwear.watch.o66gl.bin",
    bytes: 52_727_815,
    sha256: "6c0e88e2e788b28cd03c23ef2ab5e1329e5330a3819ed66955357fe18e9b6437",
    layout: &layout::CLASSIC_V9,
    quick_app_note: None,
};

pub(crate) const P62LTE_3_112_036: Firmware = Firmware {
    version: "3.112.036",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v3.112.036-6db8c360/miwear.watch.p62lte_v3.112.036_full_598173e8.bin",
    bytes: 288_441_451,
    sha256: "598173e8470cd2f50d760cba774874876785156e5dd7eb88dfcf2953946907ba",
    layout: &layout::P62_3,
    quick_app_note: None,
};

pub(crate) const P62LTE_3_112_035: Firmware = Firmware {
    version: "3.112.035",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62lte-v3.112.035-6c600cab/miwear.watch.p62lte_v3.112.035_full_adbe74f0.bin",
    bytes: 288_449_081,
    sha256: "adbe74f0392aeb31dbd4950fd969b60034fd4a21541ac2a799e504a1dd3d7d55",
    layout: &layout::P62_3,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const P67TC_3_101_028: Firmware = Firmware {
    version: "3.101.028",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67tc-v3.101.028-23bacffb/miwear.watch.p67tc_v3.101.028_full_a1d6e3e0.bin",
    bytes: 90_341_009,
    sha256: "a1d6e3e08a1c43dd142739c172896bfd271deb6786d218692c66ad76b047a3d1",
    layout: &layout::P67,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const P67GL_3_201_026: Firmware = Firmware {
    version: "3.201.026",
    url: "https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases/download/miwear.watch.p67gl-3.201.026/e34148c0806208d86071600eb725887b_upd_miwear.watch.p67gl.bin",
    bytes: 70_729_723,
    sha256: "0cced8fc41585531b7b84a3a0343062ba0653715760d6326da38bf048cee07ad",
    layout: &layout::P67,
    quick_app_note: Some(QuickAppNote::NoService),
};

#[cfg(velalab_device_lab)]
pub(crate) const P67GLN_3_201_016: Firmware = Firmware {
    version: "3.201.016",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p67gln-v3.201.016-24c14545/miwear.watch.p67gln_v3.201.016_full_a5a99272.bin",
    bytes: 70_152_210,
    sha256: "a5a992722bf87ef94a1f57b422d8fd4d53ebcc6e15f0f9d4802375dbb8aa8e87",
    layout: &layout::P67,
    quick_app_note: Some(QuickAppNote::NoService),
};

pub(crate) const P62_3_102_036: Firmware = Firmware {
    version: "3.102.036",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v3.102.036-731261bf/miwear.watch.p62_v3.102.036_full_5e104c90.bin",
    bytes: 285_730_999,
    sha256: "5e104c90f9256cdda85c91c785874242646d39d8249e7ccb7fec298de32e093c",
    layout: &layout::P62_3,
    quick_app_note: None,
};

pub(crate) const P62_3_102_035: Firmware = Firmware {
    version: "3.102.035",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.p62-v3.102.035-87912b61/miwear.watch.p62_v3.102.035_full_37669458.bin",
    bytes: 285_746_184,
    sha256: "37669458e5b5de510886b3fb8c03474b05f226fa511599ab446d347e3b12f1d2",
    layout: &layout::P62_3,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const Q65_4_100_121: Firmware = Firmware {
    version: "4.100.121",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65-v4.100.121-f9a7de67/miwear.watch.q65_v4.100.121_full_bb1b593b.bin",
    bytes: 173_705_914,
    sha256: "bb1b593bab89ff9dbf1f78f53732192201d38b58410be6b5a3b011486362536b",
    layout: &layout::Q65,
    quick_app_note: None,
};

#[cfg(velalab_device_lab)]
pub(crate) const Q65_4_100_133: Firmware = Firmware {
    version: "4.100.133",
    url: "https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases/download/firmware-miwear.watch.q65-v4.100.133-c040cb4a/miwear.watch.q65_v4.100.133_full_d3e0a75a.bin",
    bytes: 169_684_683,
    sha256: "d3e0a75a0b938f4fe2d5495dc4f578c3fdd754384972413d1b24f0a9fcb74b06",
    layout: &layout::Q65,
    quick_app_note: None,
};
