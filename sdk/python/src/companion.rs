//! Companion operations always go through the owner of this emulator session.
use crate::{
    host::Session,
    streams::Stream,
    task::{Task, parse},
};
use emulator::{interconnect::Cursor, phone};
use pyo3::prelude::*;

#[pymethods]
impl Session {
    fn open_astrobox(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.companion().open_astrobox().await })
    }
    fn connect_companion(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.companion().connect().await })
    }
    fn disconnect_companion(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.companion().disconnect().await })
    }
    fn xring_hci_port(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.xring_hci_port().await })
    }
    fn set_peer(&self, package: String, state: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let state = parse(state)?;
        Ok(Task::data(async move {
            s.set_interconnect_peer(&package, state).await
        }))
    }
    fn send_interconnect(&self, package: String, data: &[u8]) -> Task {
        let s = self.0.clone();
        let data = data.to_vec();
        Task::data(async move { s.send_interconnect(&package, data).await })
    }
    fn interconnect_messages(
        &self,
        package: Option<String>,
        cursor: &Bound<'_, PyAny>,
    ) -> PyResult<Task> {
        let s = self.0.clone();
        let cursor: Option<Cursor> = parse(cursor)?;
        Ok(Task::data(async move {
            s.interconnect_messages(package.as_deref(), cursor.as_ref())
                .await
        }))
    }
    fn subscribe_interconnect(
        &self,
        package: Option<String>,
        cursor: &Bound<'_, PyAny>,
    ) -> PyResult<Task> {
        let s = self.0.clone();
        let cursor: Option<Cursor> = parse(cursor)?;
        Ok(Task::object(async move {
            Ok(Stream::messages(
                s.subscribe_interconnect(package.as_deref(), cursor.as_ref())
                    .await?,
            ))
        }))
    }

    fn phone_events(&self, after: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let after: Option<phone::Cursor> = parse(after)?;
        Ok(Task::data(async move {
            s.companion().events(after.as_ref()).await
        }))
    }

    fn post_notice(&self, notice: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let notice = parse(notice)?;
        Ok(Task::data(async move {
            s.companion().post_notice(notice).await
        }))
    }

    fn withdraw_notice(&self, source: String, id: u32) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.companion().withdraw_notice(&source, id).await })
    }

    fn phone_request(&self, query: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let query = parse(query)?;
        Ok(Task::data(
            async move { s.companion().request(query).await },
        ))
    }

    fn phone_configure(&self, setting: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let setting = parse(setting)?;
        Ok(Task::data(
            async move { s.companion().configure(setting).await },
        ))
    }

    fn reorder_apps(&self, cursor: &Bound<'_, PyAny>, indices: Vec<usize>) -> PyResult<Task> {
        let s = self.0.clone();
        let cursor = parse(cursor)?;
        Ok(Task::data(async move {
            s.companion().reorder_apps(&cursor, &indices).await
        }))
    }

    fn send_weather(&self, weather: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let weather = parse(weather)?;
        Ok(Task::data(async move {
            s.companion().send_weather(weather).await
        }))
    }

    fn request_weather_locations(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.companion().request_weather_locations().await })
    }

    fn add_weather_location(&self, city: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let city = parse(city)?;
        Ok(Task::data(async move {
            s.companion().add_weather_location(city).await
        }))
    }

    fn remove_weather_location(&self, city: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let city = parse(city)?;
        Ok(Task::data(async move {
            s.companion().remove_weather_location(city).await
        }))
    }

    fn request_weather_config(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.companion().request_weather_config().await })
    }

    fn set_weather_config(&self, unit: &Bound<'_, PyAny>, alerts: bool) -> PyResult<Task> {
        let s = self.0.clone();
        let unit = parse(unit)?;
        Ok(Task::data(async move {
            s.companion().set_weather_config(unit, alerts).await
        }))
    }
}
