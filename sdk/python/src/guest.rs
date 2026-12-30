//! Live file and terminal operations. Guest paths never become host paths.
//! Use private, short-lived files for the Rust API's path-only transfers.
use crate::{
    host::Session,
    task::{Task, parse},
    transfer::{Source, collect},
};
use emulator::{ErrorCode, guest};
use pyo3::prelude::*;
use std::{path::PathBuf, sync::Arc};
use tokio::sync::Mutex;

#[pymethods]
impl Session {
    fn stat(&self, path: String) -> Task {
        let s = self.0.clone();
        Task::data(async move {
            let st = s.files().stat(&path).await?;
            Ok((st.directory(), st.regular(), st))
        })
    }

    fn list(&self, path: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.files().list(&path).await })
    }

    fn mkdir(&self, path: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.files().mkdir(&path).await })
    }

    fn rename(&self, path: String, dest: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.files().rename(&path, &dest).await })
    }

    fn remove(&self, path: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.files().remove(&path).await })
    }

    fn get(&self, path: String, output: PathBuf) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.files().get(&path, &output).await })
    }

    fn put(&self, input: PathBuf, dest: String, replace: bool) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.files().put(&input, &dest, replace).await })
    }

    fn read_bytes(&self, path: String) -> Task {
        let s = self.0.clone();
        Task::object(async move {
            let dir = tempfile::tempdir()?;
            let file = dir.path().join("payload");
            s.files().get(&path, &file).await?;
            collect(dir, file).await
        })
    }

    fn write_bytes(&self, dest: String, input: Vec<u8>, replace: bool) -> Task {
        let s = self.0.clone();
        Task::data(async move {
            let (path, _tmp) = Source::Memory(input).stage(".bin").await?;
            s.files().put(&path, &dest, replace).await
        })
    }

    fn guest_info(&self, challenge: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let challenge = parse(challenge)?;
        Ok(Task::data(async move { s.guest_info(challenge).await }))
    }

    fn tasks(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.tasks().await })
    }

    fn storage(&self, path: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.storage(&path).await })
    }

    fn diagnostics(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.diagnostics().await })
    }

    fn host_resources(&self) -> Task {
        let s = self.0.clone();
        Task::blocking(move || s.host_resources())
    }

    fn gdb_script(&self) -> Task {
        let s = self.0.clone();
        Task::blocking(move || s.gdb_script())
    }

    fn serial_shell(&self, command: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.serial_shell(&command).await })
    }

    fn shell(&self, command: String) -> Task {
        let s = self.0.clone();
        Task::object(async move { s.shell(&command).await })
    }

    fn terminal(&self) -> Task {
        let s = self.0.clone();
        Task::object(async move {
            let terminal = s.terminal().await?;
            Ok(Terminal {
                pid: terminal.pid,
                inner: Arc::new(Mutex::new(Some(terminal))),
            })
        })
    }
}

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Terminal {
    #[pyo3(get)]
    pid: u32,
    inner: Arc<Mutex<Option<guest::GuestTerminal>>>,
}

fn busy(_: tokio::sync::TryLockError) -> emulator::OperationError {
    ErrorCode::Busy.with_message("a terminal operation is in progress")
}

#[pymethods]
impl Terminal {
    #[getter]
    fn closed(&self) -> bool {
        self.inner.try_lock().is_ok_and(|t| t.is_none())
    }

    fn step(&self, data: Vec<u8>) -> Task {
        let slot = self.inner.clone();
        Task::object(async move {
            let mut guard = slot.try_lock().map_err(busy)?;
            let terminal = guard
                .as_mut()
                .ok_or_else(|| ErrorCode::InvalidArgument.with_message("terminal closed"))?;
            let frame = terminal.step(&data).await?;
            if frame.closed {
                *guard = None;
            }
            Ok((frame.written, frame.output, frame.closed))
        })
    }

    fn close(&self) -> Task {
        let slot = self.inner.clone();
        Task::data(async move {
            let terminal = slot.try_lock().map_err(busy)?.take();
            if let Some(t) = terminal {
                t.close().await?;
            }
            Ok(())
        })
    }
}

#[pyfunction]
pub(crate) fn firmware_bindings(board: String, version: String, ap: Vec<u8>) -> Task {
    Task::blocking(move || guest::firmware_bindings(&board, &version, &ap))
}

#[pyfunction]
pub(crate) fn uart_faults(text: String) -> Task {
    Task::blocking(move || Ok(emulator::faults::uart_faults(&text)))
}

#[pyfunction]
pub(crate) fn parse_time(text: String) -> Task {
    Task::blocking(move || Ok(emulator::parse_time(&text)?.to_rfc3339()))
}
