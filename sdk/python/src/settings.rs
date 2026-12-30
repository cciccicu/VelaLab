//! Keep the Rust write receipt (including its boot identity) in the extension.
use crate::{
    host::{Device, Session},
    task::{Task, parse, seconds},
};
use emulator::settings::WriteReceipt;
use pyo3::{IntoPyObjectExt, prelude::*};
use pythonize::pythonize;
use std::sync::Arc;

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Write(Arc<WriteReceipt>);

#[pymethods]
impl Device {
    fn settings_catalog(&self) -> Task {
        let d = self.0.clone();
        Task::blocking(move || d.settings_catalog())
    }
}

#[pymethods]
impl Session {
    fn settings_read(&self, key: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let key = parse(key)?;
        Ok(Task::data(async move { s.settings().read(key).await }))
    }

    fn settings_write(&self, value: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let value = parse(value)?;
        Ok(Task::map(
            async move { s.settings().write(value).await },
            |py, receipt| {
                let observed = pythonize(py, &receipt)?;
                (observed, Write(Arc::new(receipt))).into_py_any(py)
            },
        ))
    }

    fn wait_published(&self, receipt: &Write, timeout: f64) -> PyResult<Task> {
        let s = self.0.clone();
        let receipt = receipt.0.clone();
        let limit = seconds(timeout)?;
        Ok(Task::data(async move {
            Ok(s.settings().wait_published(&receipt, limit).await?)
        }))
    }

    fn settings_commit(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.settings().commit().await })
    }
}
