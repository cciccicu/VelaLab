//! One lazy Rust future per operation. The blocking and asyncio entry points
//! share the runtime (including watch producers) and take the same future.
use anyhow::Result;
use emulator::{AppActionError, ErrorCode, InteractionError, OperationError, guest, install};
use pyo3::{
    IntoPyObjectExt,
    exceptions::{PyException, PyRuntimeError},
    prelude::*,
    types::PyDict,
};
use pyo3_async_runtimes::tokio::{future_into_py, get_runtime};
use pythonize::{depythonize, pythonize};
use serde::{Serialize, de::DeserializeOwned};
use std::{pin::Pin, sync::Mutex, time::Duration};

pyo3::create_exception!(_native, Error, PyException);

fn details(py: Python<'_>, error: &anyhow::Error) -> PyResult<PyErr> {
    let extra = PyDict::new(py);
    let cause = if let Some(e) = error.downcast_ref::<velalab_canopus_development::Failure>() {
        extra.set_item("report", pythonize(py, &e.report)?)?;
        pythonize(py, &e.cause)?
    } else if let Some(e) = error.downcast_ref::<official::Failure>() {
        pythonize(py, e)?
    } else {
        pythonize(py, &OperationError::classify(error))?
    };
    if let Some(e) = error.downcast_ref::<guest::GuestError>() {
        extra.set_item("guest_errno", e.0)?;
    }
    if let Some(e) = error.downcast_ref::<emulator::settings::PublicationError>() {
        extra.set_item("last", pythonize(py, &e.last)?)?;
    }
    if let Some(e) = error.downcast_ref::<install::Failure>() {
        extra.set_item("receipt", pythonize(py, &e.receipt)?)?;
    }
    if let Some(e) = error.downcast_ref::<AppActionError>() {
        extra.set_item("completed", pythonize(py, &e.completed)?)?;
    }
    if let Some(e) = error.downcast_ref::<InteractionError>() {
        extra.set_item("completed", crate::input::steps(py, &e.completed)?)?;
        extra.set_item("delivery", pythonize(py, &e.delivery)?)?;
    }
    Ok(Error::new_err((cause.unbind(), extra.unbind())))
}

pub(crate) fn failure(error: anyhow::Error) -> PyErr {
    Python::attach(|py| details(py, &error).unwrap_or_else(|e| e))
}

pub(crate) fn argument(message: impl Into<String>) -> PyErr {
    failure(ErrorCode::InvalidArgument.with_message(message).into())
}

pub(crate) fn parse<T: DeserializeOwned>(obj: &Bound<'_, PyAny>) -> PyResult<T> {
    depythonize(obj).map_err(|e| argument(e.to_string()))
}

pub(crate) fn seconds(value: f64) -> PyResult<Duration> {
    Duration::try_from_secs_f64(value)
        .ok()
        .filter(|d| !d.is_zero())
        .ok_or_else(|| argument("timeout must be a finite, positive number of seconds"))
}

type Pending = Pin<Box<dyn Future<Output = PyResult<Py<PyAny>>> + Send>>;

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Task(Mutex<Option<Pending>>);

impl Task {
    pub(crate) fn map<T: Send + 'static>(
        future: impl Future<Output = Result<T>> + Send + 'static,
        convert: impl FnOnce(Python<'_>, T) -> PyResult<Py<PyAny>> + Send + 'static,
    ) -> Self {
        let work = async move {
            let value = future.await.map_err(failure)?;
            Python::attach(|py| convert(py, value))
        };
        Self(Mutex::new(Some(Box::pin(work))))
    }

    pub(crate) fn data<T: Serialize + Send + 'static>(
        future: impl Future<Output = Result<T>> + Send + 'static,
    ) -> Self {
        Self::map(future, |py, value| Ok(pythonize(py, &value)?.unbind()))
    }

    pub(crate) fn object<T: for<'py> IntoPyObject<'py> + Send + 'static>(
        future: impl Future<Output = Result<T>> + Send + 'static,
    ) -> Self {
        Self::map(future, |py, value| value.into_py_any(py))
    }

    pub(crate) fn blocking<T: Serialize + Send + 'static>(
        work: impl FnOnce() -> Result<T> + Send + 'static,
    ) -> Self {
        Self::data(async move { tokio::task::spawn_blocking(work).await? })
    }

    fn take(&self) -> PyResult<Pending> {
        self.0
            .lock()
            .unwrap()
            .take()
            .ok_or_else(|| PyRuntimeError::new_err("operation already consumed"))
    }
}

#[pymethods]
impl Task {
    fn wait(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let mut future = self.take()?;
        py.detach(move || {
            get_runtime().block_on(async {
                // Keep Ctrl-C usable even while no frames or messages arrive.
                loop {
                    tokio::select! {
                        biased;
                        result = &mut future => return result,
                        _ = tokio::time::sleep(Duration::from_millis(200)) => {
                            Python::attach(|py| py.check_signals())?;
                        }
                    }
                }
            })
        })
    }

    fn aio<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        future_into_py(py, self.take()?)
    }
}
