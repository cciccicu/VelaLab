use crate::task::{Task, argument, failure, parse, seconds};
use anyhow::Result;
use emulator::{ConfigUpdate, DevelopmentSetup, Model, OverviewOptions, SetupChange, StartOptions};
use pyo3::prelude::*;
use pythonize::pythonize;
use serde::Serialize;
use std::path::{PathBuf, absolute};

#[derive(Serialize)]
struct Preset {
    #[serde(flatten)]
    model: &'static Model,
    alias: Option<&'static str>,
    variant: emulator::Variant,
    firmware: &'static [emulator::Firmware],
    local_firmware_only: bool,
    hardware: Vec<emulator::HardwareCapability>,
}

#[pyfunction]
pub(crate) fn models(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let presets: Vec<_> = emulator::MODELS
        .iter()
        .map(|model| Preset {
            model,
            alias: model.alias(),
            variant: model.variant(),
            firmware: model.versions,
            local_firmware_only: model.requires_local_firmware(),
            hardware: model.hardware(),
        })
        .collect();
    Ok(pythonize(py, &presets)?)
}

#[pyfunction]
pub(crate) fn visible_span(board: &str, y: u16) -> PyResult<(u16, u16)> {
    let span = Model::find(board).map_err(failure)?.visible_span(y);
    Ok((span.start, span.end))
}

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Update(ConfigUpdate);

#[pymethods]
impl Update {
    #[new]
    fn new(
        display_name: Option<String>,
        service: Option<&Bound<'_, PyAny>>,
        setup: Option<String>,
        clear_setup: bool,
    ) -> PyResult<Self> {
        let development_setup = match (setup, clear_setup) {
            (Some(_), true) => {
                return Err(argument("setup and clear_setup are mutually exclusive"));
            }
            (Some(language), false) => SetupChange::Set(DevelopmentSetup { language }),
            (None, true) => SetupChange::Clear,
            (None, false) => SetupChange::Keep,
        };
        Ok(Self(ConfigUpdate {
            display_name,
            debug_service: service.map(parse).transpose()?,
            development_setup,
        }))
    }
}

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Host(pub(crate) emulator::Host);

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Device(pub(crate) emulator::Device);

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Session(pub(crate) emulator::Session);

#[pymethods]
impl Host {
    #[new]
    fn new(root: PathBuf) -> PyResult<Self> {
        Ok(Self(
            emulator::Host::at_root(&absolute(root)?).map_err(failure)?,
        ))
    }

    #[staticmethod]
    fn from_paths(worker: PathBuf, qemu: PathBuf, instances: PathBuf) -> PyResult<Self> {
        Ok(Self(emulator::Host::new(
            absolute(worker)?,
            absolute(qemu)?,
            absolute(instances)?,
        )))
    }

    fn firmware_cache(&self) -> Task {
        let host = self.0.clone();
        Task::blocking(move || host.firmware_cache())
    }

    fn remove_cached_firmware(&self, board: String, version: String) -> Task {
        let host = self.0.clone();
        Task::blocking(move || host.remove_cached_firmware(&board, &version))
    }

    fn devices(&self) -> Task {
        let host = self.0.clone();
        Task::blocking(move || host.devices())
    }

    fn device(&self, name: String) -> Task {
        let host = self.0.clone();
        Task::object(async move {
            Ok(Device(
                tokio::task::spawn_blocking(move || host.device(&name)).await??,
            ))
        })
    }

    fn create(
        &self,
        board: String,
        name: String,
        version: Option<String>,
        ota: Option<PathBuf>,
        update: &Update,
    ) -> Task {
        let host = self.0.clone();
        let update = update.0.clone();
        Task::object(async move {
            host.create(&board, version.as_deref(), &name, ota.as_deref(), update)
                .await?;
            Ok(Device(host.device(&name)?))
        })
    }
}

// serde flattens the device and probe for text clients. Pass the Rust
// screen-state decision separately so the SDK never infers it from a model.
pub(crate) fn status(s: emulator::Status) -> (emulator::Status, Option<emulator::ScreenState>) {
    let screen = s.probe.as_ref().map(emulator::Probe::screen_state);
    (s, screen)
}

#[pymethods]
impl Device {
    fn identity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Ok(pythonize(py, self.0.identity())?)
    }

    #[getter]
    fn instance(&self) -> &str {
        self.0.instance()
    }

    fn config(&self) -> Task {
        let d = self.0.clone();
        Task::blocking(move || d.config())
    }

    fn update_config(&self, update: &Update) -> Task {
        let d = self.0.clone();
        let update = update.0.clone();
        Task::blocking(move || d.update_config(update))
    }

    fn clone_to(&self, name: String, display_name: Option<String>) -> Task {
        let device = self.0.clone();
        Task::blocking(move || device.offline()?.clone_to(&name, display_name))
    }

    fn factory_reset(&self, ota: Option<PathBuf>) -> Task {
        let device = self.0.clone();
        Task::blocking(move || {
            let reset = device.offline()?.factory_reset(ota.as_deref())?;
            Ok((reset.identity, reset.cleanup_error.map(|e| e.to_string())))
        })
    }

    fn canopus_development(&self, request: &Bound<'_, PyAny>) -> PyResult<Task> {
        let device = self.0.clone();
        let action = parse(request)?;
        Ok(Task::data(async move {
            Ok(velalab_canopus_development::execute(&device, action).await?)
        }))
    }

    fn offline_list(&self, partition: String, path: String, romfs: bool) -> Task {
        let device = self.0.clone();
        Task::blocking(move || {
            let offline = device.offline()?;
            if romfs {
                offline.romfs(&partition)?.list(&path)
            } else {
                offline.files(&partition)?.list(&path)
            }
        })
    }

    fn offline_read(&self, partition: String, path: String, romfs: bool) -> Task {
        let device = self.0.clone();
        Task::object(async move {
            tokio::task::spawn_blocking(move || {
                let offline = device.offline()?;
                if romfs {
                    Ok(offline.romfs(&partition)?.read(&path, usize::MAX)?.to_vec())
                } else {
                    offline.files(&partition)?.read(&path, usize::MAX)
                }
            })
            .await?
        })
    }

    fn offline_edit(
        &self,
        partition: String,
        op: &str,
        path: String,
        to: String,
        data: Vec<u8>,
        replace: bool,
    ) -> Task {
        let device = self.0.clone();
        let op = op.to_owned();
        Task::blocking(move || {
            use emulator::offline::Edit;
            let edit = match op.as_str() {
                "put" => Edit::Put {
                    path: &path,
                    data: &data,
                    replace,
                },
                "mkdir" => Edit::Mkdir(&path),
                "rename" => Edit::Rename {
                    from: &path,
                    to: &to,
                },
                "remove" => Edit::Remove(&path),
                _ => anyhow::bail!("未知的文件操作"),
            };
            device.offline()?.edit_files(&partition, &[edit])
        })
    }

    fn delete(&self) -> Task {
        let d = self.0.clone();
        Task::blocking(move || d.delete())
    }

    fn session(&self) -> Task {
        let d = self.0.clone();
        Task::object(async move { Ok(Session(d.session()?)) })
    }

    fn start(
        &self,
        restart: Option<bool>,
        wait: bool,
        timeout: Option<f64>,
        debug: bool,
    ) -> PyResult<Task> {
        let d = self.0.clone();
        if !wait && timeout.is_some() {
            return Err(argument("timeout requires wait=True"));
        }
        let options = StartOptions {
            wait,
            wait_timeout: timeout.map(seconds).transpose()?,
            debug,
        };
        Ok(Task::data(async move {
            let started = match restart {
                None => d.start(options).await?,
                Some(force) => d.restart(force, options).await?,
            };
            Ok((status(started.status), started.guest_preferences))
        }))
    }

    fn stop(&self, force: bool) -> Task {
        let d = self.0.clone();
        Task::data(async move { d.stop(force).await })
    }

    fn status(&self) -> Task {
        let d = self.0.clone();
        Task::data(async move { d.status().await.map(status) })
    }

    fn overview(
        &self,
        tasks: bool,
        registers: bool,
        gdb_script: bool,
        storage: Option<String>,
    ) -> Task {
        let d = self.0.clone();
        let options = OverviewOptions {
            tasks,
            registers,
            gdb_script,
            storage,
            ..Default::default()
        };
        Task::data(async move {
            let overview = d.overview(options).await?;
            let screen = overview
                .status
                .probe
                .as_ref()
                .map(emulator::Probe::screen_state);
            Ok((overview, screen))
        })
    }

    fn faults(&self) -> Task {
        let d = self.0.clone();
        Task::data(async move { d.faults().await })
    }

    fn logs(&self, lines: usize) -> Task {
        let d = self.0.clone();
        Task::blocking(move || d.logs(lines))
    }
}

async fn ready(s: &emulator::Session) -> Result<emulator::Status> {
    let mut stream = s.subscribe_status().await?;
    loop {
        {
            let sample = stream.borrow_and_update();
            let current = sample
                .as_ref()
                .map_err(|e| emulator::OperationError::classify(e))?;
            if let Some(e) = &current.worker_error {
                return Err(e.clone().into());
            }
            match &current.boot {
                Some(emulator::BootState::Ready) => return Ok(current.clone()),
                Some(emulator::BootState::Failed { error }) => return Err(error.clone().into()),
                _ => {}
            }
        }
        stream.changed().await?;
    }
}

#[pymethods]
impl Session {
    #[getter]
    fn id(&self) -> &str {
        self.0.id()
    }

    fn with_raw_screen(&self, raw: bool) -> Self {
        Self(self.0.clone().with_raw_screen(raw))
    }

    fn status(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.status().await.map(status) })
    }

    fn pause(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.pause().await })
    }

    fn resume(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.resume().await })
    }

    fn nsh_commands(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.nsh_commands().await })
    }

    fn wait_ready(&self, timeout: Option<f64>) -> PyResult<Task> {
        let s = self.0.clone();
        let limit = timeout.map(seconds).transpose()?;
        Ok(Task::data(async move {
            let sample = match limit {
                Some(d) => tokio::time::timeout(d, ready(&s)).await??,
                None => ready(&s).await?,
            };
            Ok(status(sample))
        }))
    }
}
