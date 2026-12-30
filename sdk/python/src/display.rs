//! Keep the Rust RGB buffer alive until the client actually requests bytes.
//! In particular a dropped frame never needs to be encoded, copied or written.
use crate::{
    host::Session,
    task::{Task, failure, seconds},
};
use pyo3::{IntoPyObjectExt, prelude::*, types::PyBytes};
use pythonize::pythonize;
use std::path::PathBuf;

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Frame(pub(crate) emulator::Frame);

#[pymethods]
impl Frame {
    #[getter]
    fn captured(&self) -> &str {
        &self.0.captured
    }

    #[getter]
    fn rgb<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.0.rgb)
    }

    fn png(&self) -> Task {
        let frame = self.0.clone();
        Task::object(async move { tokio::task::spawn_blocking(move || frame.png()).await? })
    }
}

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct WidgetTree(emulator::WidgetTree);

#[pymethods]
impl WidgetTree {
    fn data<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, &self.0)?)
    }

    fn ids_at(&self, x: u16, y: u16) -> PyResult<Vec<u32>> {
        let mut sample = self.0.clone();
        sample.retain_at([x, y]).map_err(failure)?;
        Ok(sample.nodes.into_iter().map(|node| node.id).collect())
    }
}

#[pymethods]
impl Session {
    fn frame(&self) -> Task {
        let s = self.0.clone();
        Task::object(async move { s.frame().await.map(Frame) })
    }

    fn screenshot(&self, path: Option<PathBuf>) -> Task {
        let s = self.0.clone();
        Task::map(
            async move { s.screenshot(path.as_deref()).await },
            |py, shot| (pythonize(py, &shot)?, PyBytes::new(py, &shot.png)).into_py_any(py),
        )
    }

    fn inspect(&self) -> Task {
        let s = self.0.clone();
        Task::object(async move { s.inspect().await.map(WidgetTree) })
    }

    fn wait_for_widgets(
        &self,
        text: Option<String>,
        after: Option<String>,
        timeout: Option<f64>,
    ) -> PyResult<Task> {
        let s = self.0.clone();
        let limit = timeout.map(seconds).transpose()?;
        Ok(Task::object(async move {
            let observation = s.wait_for_widgets(text.as_deref(), after.as_deref());
            let tree = match limit {
                Some(duration) => tokio::time::timeout(duration, observation).await??,
                None => observation.await?,
            };
            Ok(WidgetTree(tree))
        }))
    }
}
