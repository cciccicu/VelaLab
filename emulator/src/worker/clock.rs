//! Translate the board's CPU and graphics timing into one QEMU clock.
use crate::model::Tcg;
use tokio::process::Command;

pub(super) fn configure(cmd: &mut Command, tcg: Tcg, xring: bool) {
    let Tcg::Single {
        shift,
        timed_graphics,
    } = tcg
    else {
        return;
    };
    cmd.args(["-accel", "tcg,thread=single"]);
    if !tcg.uses_instruction_clock(xring) {
        return;
    }
    if timed_graphics {
        // See qemu-miwear emu/TIMING.md. Without an instruction clock,
        // wall time spent rasterising would be charged a second time.
        // Keep the guest behind the host, even on fast machines.
        cmd.args(["-global", "driver=vsi.vglite,property=timing,value=on"]);
        cmd.arg("-icount")
            .arg(format!("shift={shift},align=on,sleep=on,exact-io=off"));
    } else {
        cmd.arg("-icount").arg(format!("shift={shift}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(tcg: Tcg, xring: bool) -> Vec<String> {
        let mut cmd = Command::new("qemu-system-arm");
        configure(&mut cmd, tcg, xring);
        cmd.as_std()
            .get_args()
            .map(|s| s.to_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn bes_host_timing_tracks_the_emitted_clock_on_every_board() {
        for model in crate::model::registered() {
            let argv = args(model.tcg, model.is_xring());
            assert_eq!(
                model.uses_bes_instruction_clock(),
                !model.is_xring() && argv.iter().any(|arg| arg == "-icount"),
                "{}",
                model.board
            );
        }
    }

    #[test]
    fn preserve_plain_parallel_and_serial_clocks() {
        assert!(args(Tcg::Parallel, false).is_empty());
        assert!(!Tcg::Parallel.uses_instruction_clock(true));
        for (board, shift) in [("n62s", 3), ("n62", 4)] {
            let mode = crate::Model::find(board).unwrap().tcg;
            let expected = [
                "-accel",
                "tcg,thread=single",
                "-icount",
                &format!("shift={shift}"),
            ];
            assert_eq!(args(mode, true), expected);
            let n = if cfg!(target_os = "linux") { 4 } else { 2 };
            assert_eq!(args(mode, false), &expected[..n]);
        }
    }

    #[test]
    fn graphics_completion_always_has_one_aligned_cpu_clock() {
        let mode = Tcg::VGLITE;
        assert_eq!(
            args(mode, false),
            [
                "-accel",
                "tcg,thread=single",
                "-global",
                "driver=vsi.vglite,property=timing,value=on",
                "-icount",
                "shift=3,align=on,sleep=on,exact-io=off",
            ]
        );
        #[cfg(velalab_device_lab)]
        for board in ["q65", "q65gl", "p67gl", "p67gln", "p67glt"] {
            let selected = crate::Model::find(board).unwrap();
            assert!(selected.uses_bes_instruction_clock(), "{board}");
            assert_eq!(args(selected.tcg, false), args(mode, false), "{board}");
        }
        #[cfg(velalab_device_lab)]
        for board in ["p67", "p67tc"] {
            let selected = crate::Model::find(board).unwrap();
            assert!(args(selected.tcg, false).is_empty(), "{board}");
        }
    }
}
