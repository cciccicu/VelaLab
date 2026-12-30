//! A tail follows the public live cursor. Poll only while a caller is waiting,
//! so an idle notebook cannot retain a guest connection or accumulate a queue.
use crate::{
    host::{Device, Session},
    streams::Stream,
    task::{Task, argument, parse, seconds},
};
use anyhow::Result;
use emulator::{LogBatch, LogSource, guest::GuestLogCursor};
use pyo3::prelude::*;
use pythonize::pythonize;
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::time::{Instant, sleep_until};

pub(crate) struct Sample {
    batch: LogBatch,
    collected_at: SystemTime,
}

impl Sample {
    fn new(batch: LogBatch) -> Self {
        Self {
            batch,
            collected_at: SystemTime::now(),
        }
    }
}

pub(crate) fn encode(py: Python<'_>, sample: &Sample) -> PyResult<Py<PyAny>> {
    let batch = &sample.batch;
    let dict = pythonize(py, batch)?;
    dict.set_item(
        "collected_at",
        sample
            .collected_at
            .duration_since(UNIX_EPOCH)
            .map_err(|e| crate::task::failure(e.into()))?
            .as_secs_f64(),
    )?;
    let entries = dict.get_item("entries")?;
    for (i, entry) in batch.entries.iter().enumerate() {
        entries
            .get_item(i)?
            .set_item("is_error", entry.is_error())?;
    }
    Ok(dict.unbind())
}

#[derive(Clone, Copy)]
struct Query {
    source: LogSource,
    lines: usize,
    errors_only: bool,
}

impl Query {
    async fn read(
        &self,
        session: &emulator::Session,
        cursor: Option<&GuestLogCursor>,
    ) -> Result<Sample> {
        session
            .read_log(self.source, self.lines, self.errors_only, cursor)
            .await
            .map(Sample::new)
    }
}

pub(crate) struct Tail {
    session: emulator::Session,
    query: Query,
    interval: Duration,
    last: Arc<Sample>,
    due: Instant,
    pending: bool,
    in_flight: Option<tokio::task::JoinHandle<Result<Sample>>>,
}

impl Drop for Tail {
    fn drop(&mut self) {
        if let Some(read) = &self.in_flight {
            read.abort();
        }
    }
}

impl Tail {
    pub(crate) fn acknowledge(&mut self) {
        self.pending = false;
    }
    pub(crate) async fn next(&mut self) -> Result<Arc<Sample>> {
        while !self.pending {
            sleep_until(self.due).await;
            // A recv deadline only ends this wait. Reuse the same mailbox
            // request (and its cursor) when the next caller resumes.
            let read = self.in_flight.get_or_insert_with(|| {
                let session = self.session.clone();
                let last = self.last.clone();
                let query = self.query;
                tokio::spawn(async move { query.read(&session, last.batch.cursor.as_ref()).await })
            });
            let result = read.await;
            self.in_flight = None;
            let batch = result??;
            self.due = Instant::now() + self.interval;
            self.pending =
                !batch.batch.entries.is_empty() || batch.batch.gap || batch.batch.truncated;
            self.last = Arc::new(batch);
        }
        Ok(self.last.clone())
    }
}

#[pymethods]
impl Session {
    fn read_log(
        &self,
        source: &Bound<'_, PyAny>,
        lines: &Bound<'_, PyAny>,
        errors_only: bool,
        cursor: &Bound<'_, PyAny>,
    ) -> PyResult<Task> {
        let query = Query {
            source: parse(source)?,
            lines: parse(lines)?,
            errors_only,
        };
        let cursor: Option<GuestLogCursor> = parse(cursor)?;
        let s = self.0.clone();
        Ok(Task::map(
            async move { query.read(&s, cursor.as_ref()).await },
            |py, b| encode(py, &b),
        ))
    }

    fn subscribe_logs(
        &self,
        source: &Bound<'_, PyAny>,
        lines: &Bound<'_, PyAny>,
        errors_only: bool,
        cursor: &Bound<'_, PyAny>,
        interval: f64,
    ) -> PyResult<Task> {
        let query = Query {
            source: parse(source)?,
            lines: parse(lines)?,
            errors_only,
        };
        let cursor: Option<GuestLogCursor> = parse(cursor)?;
        let interval = seconds(interval)?;
        if Instant::now().checked_add(interval).is_none() {
            return Err(argument("log polling interval is out of range"));
        }
        let session = self.0.clone();
        Ok(Task::object(async move {
            let first = query.read(&session, cursor.as_ref()).await?;
            Ok(Stream::logs(Tail {
                session,
                query,
                interval,
                last: Arc::new(first),
                due: Instant::now() + interval,
                pending: true,
                in_flight: None,
            }))
        }))
    }
}

#[pymethods]
impl Device {
    fn read_log(
        &self,
        source: &Bound<'_, PyAny>,
        lines: &Bound<'_, PyAny>,
        errors_only: bool,
        cursor: &Bound<'_, PyAny>,
    ) -> PyResult<Task> {
        let source = parse(source)?;
        let lines = parse(lines)?;
        let cursor: Option<GuestLogCursor> = parse(cursor)?;
        let d = self.0.clone();
        Ok(Task::map(
            async move {
                d.read_log(source, lines, errors_only, cursor.as_ref())
                    .await
                    .map(Sample::new)
            },
            |py, b| encode(py, &b),
        ))
    }
}
