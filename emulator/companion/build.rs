// SPDX-License-Identifier: AGPL-3.0-only
use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    // Only the two headless modules from the pinned AstroBox checkout are
    // needed. Keep their inner docs intact and rustfmt out of that checkout.
    let source = PathBuf::from("../../.local/AstroBox-NG/src-tauri/modules/bluetooth/src/emu");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for name in ["codec.rs", "session.rs"] {
        let input = source.join(name);
        println!("cargo::rerun-if-changed={}", input.display());
        fs::copy(&input, out.join(name))
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", input.display())))?;
    }
    fs::write(
        out.join("bluetooth.rs"),
        "mod codec;\n#[allow(dead_code)]\nmod session;\n",
    )
}
