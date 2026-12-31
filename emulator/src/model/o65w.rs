use super::*;

pub(super) const PRESET: Model = Model {
    board: "o65w",
    name: "REDMI Watch 5 国际版",
    model_number: "M2462W1",
    astrobox_id: "",
    product: "miwear.watch.o65w",
    versions: &[catalog::O65W_2_2_111],
    experimental: true,
    storage: Storage::IndexedYaffs {
        pages: 102400,
        required: &[
            "sensorhub/vela_audio.bin",
            "nfc/thn31.bin",
            "nfc/D11700_800.bin",
            "tp/hyn_firmware.bin",
            "tp/zinitix_firmware.bin",
        ],
    },
    ..o65::PRESET
};
