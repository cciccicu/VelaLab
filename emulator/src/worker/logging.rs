//! One supervisor owns the log for its whole run, independently of its launcher.
use std::{fs::File, io::Write, path::Path, sync::Mutex};

struct RunLog(Mutex<File>);

impl log::Log for RunLog {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.level() <= log::Level::Info
            && (meta.target() == "emubt" || meta.target().starts_with("velalab_emulator::"))
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let _ = writeln!(
                self.0.lock().unwrap(),
                "{} [{}] {}: {}",
                chrono::Local::now().format("%H:%M:%S%.3f"),
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

pub(super) fn init(path: &Path) -> anyhow::Result<()> {
    let file = crate::writing(path, "创建模拟器日志", File::create(path))?;
    log::set_boxed_logger(Box::new(RunLog(Mutex::new(file))))?;
    log::set_max_level(log::LevelFilter::Info);
    Ok(())
}
