//! Private CPython extension. Use the public emulator and official SDK backends.
mod companion;
mod display;
mod guest;
mod host;
mod input;
mod logs;
mod peripherals;
mod resources;
mod settings;
mod streams;
mod task;
mod transfer;

use pyo3::prelude::*;

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("Error", m.py().get_type::<task::Error>())?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_class::<task::Task>()?;
    m.add_class::<host::Update>()?;
    m.add_class::<host::Host>()?;
    m.add_class::<host::Device>()?;
    m.add_class::<host::Session>()?;
    m.add_class::<input::Touch>()?;
    m.add_class::<settings::Write>()?;
    m.add_class::<guest::Terminal>()?;
    m.add_function(wrap_pyfunction!(guest::firmware_bindings, m)?)?;
    m.add_function(wrap_pyfunction!(guest::uart_faults, m)?)?;
    m.add_function(wrap_pyfunction!(guest::parse_time, m)?)?;
    m.add_class::<display::Frame>()?;
    m.add_class::<display::WidgetTree>()?;
    m.add_class::<streams::Stream>()?;
    m.add_function(wrap_pyfunction!(official_request, m)?)?;
    m.add_function(wrap_pyfunction!(host::models, m)?)?;
    m.add_function(wrap_pyfunction!(host::visible_span, m)?)?;
    Ok(())
}

#[pyfunction]
fn official_request(
    root: std::path::PathBuf,
    request: &Bound<'_, PyAny>,
    session: Option<String>,
) -> PyResult<task::Task> {
    let action = task::parse(request)?;
    let backend = official::Backend::at_root(root);
    Ok(task::Task::data(async move {
        backend.execute(action, session.as_deref()).await
    }))
}
