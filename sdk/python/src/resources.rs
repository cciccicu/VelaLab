//! One installation path for all three artifact kinds. Inspection, device
//! locking, file comparison, ACK interpretation and readback stay in Rust.
use crate::{
    host::{Host, Session},
    task::{Task, argument},
    transfer::{Source, collect},
};
use emulator::install::{self, ResourceKind};
use pyo3::{IntoPyObjectExt, prelude::*};
use pythonize::pythonize;
use std::path::PathBuf;

fn resource_kind(kind: &str) -> PyResult<ResourceKind> {
    match kind {
        "quick_app" => Ok(ResourceKind::QuickApp),
        "watchface" => Ok(ResourceKind::Watchface),
        "canopus" => Ok(ResourceKind::Canopus),
        _ => Err(argument("expected quick_app, watchface or canopus")),
    }
}

#[pymethods]
impl Host {
    fn deploy(
        &self,
        kind: &str,
        path: PathBuf,
        instances: Vec<String>,
        if_changed: bool,
    ) -> PyResult<Task> {
        let host = self.0.clone();
        let kind = resource_kind(kind)?;
        Ok(Task::data(async move {
            install::deploy_resource(&host, kind, &path, &instances, if_changed).await
        }))
    }
}

#[pymethods]
impl Session {
    fn install(&self, kind: &str, source: &Bound<'_, PyAny>, if_changed: bool) -> PyResult<Task> {
        let s = self.0.clone();
        let kind = resource_kind(kind)?;
        let source = Source::extract(source)?;
        Ok(Task::data(async move {
            let suffix = match kind {
                ResourceKind::QuickApp => ".rpk",
                ResourceKind::Watchface => ".bin",
                ResourceKind::Canopus => ".canopus",
            };
            let (path, _tmp) = source.stage(suffix).await?;
            Ok(s.install_resource(kind, &path, if_changed).await?)
        }))
    }

    fn registered_apps(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.registered_apps().await })
    }

    fn quickapps(&self, package: Option<String>) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.quickapps(package.as_deref()).await })
    }

    fn launch_app(&self, package: String, page: Option<String>) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.launch_app(&package, page.as_deref()).await })
    }

    fn stop_app(&self, package: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.stop_app(&package).await?) })
    }

    fn restart_app(&self, package: String, page: Option<String>) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.restart_app(&package, page.as_deref()).await?) })
    }

    fn uninstall_app(&self, package: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.uninstall_app(&package).await?) })
    }

    fn enable_app_events(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.enable_app_events().await })
    }

    fn app_data(&self, package: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.app_data(&package).await })
    }

    fn clear_app_data(&self, package: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.clear_app_data(&package).await })
    }

    fn export_app_data(&self, package: String, output: Option<PathBuf>) -> Task {
        let s = self.0.clone();
        Task::map(
            async move {
                if let Some(path) = output {
                    let stats = s.export_app_data(&package, &path).await?;
                    return Ok((stats, None));
                }
                let dir = tempfile::tempdir()?;
                let file = dir.path().join("data.zip");
                let stats = s.export_app_data(&package, &file).await?;
                let bytes = collect(dir, file).await?;
                Ok((stats, Some(bytes)))
            },
            |py, (stats, bytes)| (pythonize(py, &stats)?, bytes).into_py_any(py),
        )
    }

    fn import_app_data(&self, package: String, source: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let source = Source::extract(source)?;
        Ok(Task::data(async move {
            let (path, _tmp) = source.stage(".zip").await?;
            s.import_app_data(&package, &path).await
        }))
    }

    fn watchfaces(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.watchfaces().await })
    }

    fn set_watchface(&self, id: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.set_watchface(&id).await?) })
    }

    fn uninstall_watchface(&self, id: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.uninstall_watchface(&id).await?) })
    }

    fn canopus_info(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.canopus_info().await })
    }

    fn canopus_status(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.canopus_status().await })
    }

    fn canopus_environment(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.canopus_environment().await })
    }

    fn canopus_modules(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.canopus_modules().await })
    }

    fn set_module_enabled(&self, id: String, enabled: bool) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.set_module_enabled(&id, enabled).await?) })
    }

    fn activate_module(&self, id: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.activate_module(&id).await?) })
    }

    fn switch_module_generation(&self, id: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.switch_module_generation(&id).await?) })
    }

    fn cancel_pending_module(&self, id: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.cancel_pending_module(&id).await?) })
    }

    fn remove_module(&self, id: String) -> Task {
        let s = self.0.clone();
        Task::data(async move { Ok(s.remove_module(&id).await?) })
    }
}
