//! Touch owns the same live finger as Rust. Dropping an incomplete request
//! closes the channel, and never replays a move or a release.
use crate::{
    host::Session,
    task::{Task, parse},
};
use emulator::{ErrorCode, InputAction, InputStep, OperationError};
use pyo3::prelude::*;
use pythonize::pythonize;
use std::sync::Arc;
use tokio::sync::Mutex;

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Touch(Arc<Mutex<Option<emulator::Touch>>>);

#[pymethods]
impl Touch {
    #[getter]
    fn closed(&self) -> bool {
        self.0.try_lock().is_ok_and(|slot| slot.is_none())
    }

    fn motion(&self, point: &Bound<'_, PyAny>) -> PyResult<Task> {
        let point = parse::<Option<[u16; 2]>>(point)?;
        let slot = self.0.clone();
        Ok(Task::data(async move {
            let mut guard = slot
                .try_lock()
                .map_err(|_| ErrorCode::Busy.with_message("a touch operation is in progress"))?;
            let mut touch = guard
                .take()
                .ok_or_else(|| ErrorCode::InvalidArgument.with_message("touch already ended"))?;
            let Some(pos) = point else {
                return touch.up().await;
            };
            let result = touch.move_to(pos).await;
            // A coordinate validation failure occurs before any I/O.
            if result
                .as_ref()
                .err()
                .is_none_or(|e| OperationError::classify(e).code == ErrorCode::InvalidArgument)
            {
                *guard = Some(touch);
            }
            result
        }))
    }
}

pub(crate) fn steps(py: Python<'_>, completed: &[InputStep]) -> PyResult<Py<PyAny>> {
    let result = pythonize(py, &completed)?;
    for (index, step) in completed.iter().enumerate() {
        result.get_item(index)?.set_item("sent", step.sent())?;
    }
    Ok(result.unbind())
}

#[pymethods]
impl Session {
    fn wake(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.wake().await })
    }

    fn screen_off(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.screen_off().await })
    }

    fn keep_awake(&self, enabled: bool) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.keep_awake(enabled).await })
    }

    fn touch_down(&self, point: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let point = parse(point)?;
        Ok(Task::object(async move {
            let touch = s.touch_down(point).await?;
            Ok(Touch(Arc::new(Mutex::new(Some(touch)))))
        }))
    }

    fn tap(&self, point: &Bound<'_, PyAny>, duration: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let pos = parse(point)?;
        let ms = parse(duration)?;
        Ok(Task::data(async move { s.tap(pos, ms).await }))
    }

    fn swipe(
        &self,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        duration: &Bound<'_, PyAny>,
    ) -> PyResult<Task> {
        let s = self.0.clone();
        let from = parse(start)?;
        let to = parse(end)?;
        let ms = parse(duration)?;
        Ok(Task::data(async move { s.swipe(from, to, ms).await }))
    }

    fn button(&self, name: &Bound<'_, PyAny>, duration: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let button = parse(name)?;
        let ms = parse(duration)?;
        Ok(Task::data(async move { s.button(button, ms).await }))
    }

    fn crown(&self, steps: &Bound<'_, PyAny>, raw: bool) -> PyResult<Task> {
        let s = self.0.clone();
        let n = parse(steps)?;
        Ok(Task::data(async move {
            if raw {
                s.raw_xring_crown(n).await
            } else {
                s.crown(n).await
            }
        }))
    }

    fn interact(&self, actions: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let actions: Vec<InputAction> = parse(actions)?;
        Ok(Task::map(
            async move { Ok(s.interact(&actions).await?) },
            |py, completed| steps(py, &completed),
        ))
    }

    fn set_time(&self, value: String, cycle: Option<u8>) -> PyResult<Task> {
        let s = self.0.clone();
        let cycle = match cycle {
            None => None,
            Some(12) => Some(emulator::HourCycle::H12),
            Some(24) => Some(emulator::HourCycle::H24),
            _ => return Err(crate::task::argument("hour_cycle must be 12 or 24")),
        };
        Ok(Task::data(async move {
            s.set_time(emulator::parse_time(&value)?, cycle).await
        }))
    }

    fn hour_cycle(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move {
            Ok(s.hour_cycle().await?.map(|c| match c {
                emulator::HourCycle::H12 => 12,
                emulator::HourCycle::H24 => 24,
            }))
        })
    }

    fn hardware(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.hardware().await })
    }

    fn raw_hardware(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.raw_hardware().await })
    }

    fn set_hardware(&self, obj: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let input = parse(obj)?;
        Ok(Task::data(async move { s.set_hardware(input).await }))
    }
}
