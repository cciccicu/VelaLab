//! Never push Python callbacks from a producer. Let a single consumer wait on
//! the original Tokio receiver and keep its native buffering and error semantics.
use crate::logs::{self, Tail};
use crate::{
    display::Frame,
    host::{Device, Session, status},
    task::{Task, failure, seconds},
};
use anyhow::Result;
use emulator::{OperationError, Subscription, interconnect};
use pyo3::{IntoPyObjectExt, prelude::*};
use pythonize::pythonize;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::{Mutex as AsyncMutex, watch};

#[derive(Clone)]
enum Watch {
    Frames(Subscription<emulator::Frame>),
    Status(Subscription<emulator::Status>),
}

enum Item {
    Frame(emulator::Frame),
    Status(Box<emulator::Status>),
    Messages(Arc<interconnect::Batch>),
    Logs(Arc<logs::Sample>),
}

fn sample<T: Clone>(value: &Result<T, Arc<anyhow::Error>>) -> Result<T> {
    Ok(value
        .as_ref()
        .map_err(|e| OperationError::classify(e))?
        .clone())
}

impl Watch {
    fn latest(&self) -> Result<Item> {
        Ok(match self {
            Self::Frames(rx) => Item::Frame(sample(&rx.borrow())?),
            Self::Status(rx) => Item::Status(Box::new(sample(&rx.borrow())?)),
        })
    }

    async fn next(&mut self) -> Result<Item> {
        Ok(match self {
            Self::Frames(rx) => {
                rx.changed().await?;
                Item::Frame(sample(&rx.borrow_and_update())?)
            }
            Self::Status(rx) => {
                rx.changed().await?;
                Item::Status(Box::new(sample(&rx.borrow_and_update())?))
            }
        })
    }
}

impl Item {
    fn encode(py: Python<'_>, item: Option<Self>) -> PyResult<Py<PyAny>> {
        match item {
            Some(Self::Frame(frame)) => Frame(frame).into_py_any(py),
            Some(Self::Status(s)) => Ok(pythonize(py, &status(*s))?.unbind()),
            Some(Self::Messages(b)) => Ok(pythonize(py, b.as_ref())?.unbind()),
            Some(Self::Logs(b)) => logs::encode(py, b.as_ref()),
            None => Ok(py.None()),
        }
    }
}

enum Source {
    Latest(Watch),
    Messages {
        stream: Box<interconnect::Stream>,
        pending: Option<Arc<interconnect::Batch>>,
    },
    Logs(Box<Tail>),
}

impl Source {
    async fn next(&mut self, acknowledged: bool) -> Result<Item> {
        match self {
            Self::Latest(w) => {
                // When an asyncio task is cancelled after changed(), resample
                // the latest value instead of waiting for another change.
                if !acknowledged {
                    match w {
                        Watch::Frames(rx) => rx.mark_changed(),
                        Watch::Status(rx) => rx.mark_changed(),
                    }
                }
                w.next().await
            }
            Self::Messages { stream, pending } => {
                if acknowledged {
                    pending.take();
                }
                if let Some(batch) = pending {
                    return Ok(Item::Messages(batch.clone()));
                }
                let batch = Arc::new(stream.recv().await?);
                *pending = Some(batch.clone());
                Ok(Item::Messages(batch))
            }
            Self::Logs(tail) => {
                if acknowledged {
                    tail.acknowledge();
                }
                tail.next().await.map(Item::Logs)
            }
        }
    }
}

struct Reader {
    source: AsyncMutex<Source>,
    // Python acknowledges only after decoding succeeds. A Rust future can
    // finish before the asyncio loop dispatches its result to the caller.
    acknowledged: AtomicBool,
}

impl Reader {
    async fn next(&self) -> Result<Item> {
        let mut source = self.source.lock().await;
        let acknowledged = self.acknowledged.swap(true, Ordering::AcqRel);
        let item = source.next(acknowledged).await?;
        self.acknowledged.store(false, Ordering::Release);
        Ok(item)
    }
}

struct Active {
    // A second watch cursor can sample silent counter updates even while
    // the consuming cursor is blocked in changed().
    latest: Option<Watch>,
    reader: Arc<Reader>,
    close: watch::Sender<()>,
}

#[pyclass(frozen, module = "velalab._native")]
pub(crate) struct Stream(Mutex<Option<Active>>);

impl Stream {
    fn new(watch: Watch) -> Self {
        Self::active(Some(watch.clone()), Source::Latest(watch))
    }
    pub(crate) fn messages(stream: interconnect::Stream) -> Self {
        Self::active(
            None,
            Source::Messages {
                stream: Box::new(stream),
                pending: None,
            },
        )
    }
    pub(crate) fn logs(tail: Tail) -> Self {
        Self::active(None, Source::Logs(Box::new(tail)))
    }
    fn active(latest: Option<Watch>, source: Source) -> Self {
        Self(Mutex::new(Some(Active {
            latest,
            reader: Arc::new(Reader {
                source: AsyncMutex::new(source),
                acknowledged: AtomicBool::new(false),
            }),
            close: watch::channel(()).0,
        })))
    }
}

#[pymethods]
impl Stream {
    fn latest(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let item = self
            .0
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|a| a.latest.as_ref())
            .map(Watch::latest)
            .transpose();
        Item::encode(py, item.map_err(failure)?)
    }

    fn recv(&self, timeout: Option<f64>) -> PyResult<Task> {
        let limit = timeout.map(seconds).transpose()?;
        let active = self
            .0
            .lock()
            .unwrap()
            .as_ref()
            .map(|a| (a.reader.clone(), a.close.subscribe()));
        Ok(Task::map(
            async move {
                let Some((source, mut closed)) = active else {
                    return Ok(None);
                };
                let read = source.next();
                tokio::select! {
                    biased;
                    _ = closed.changed() => Ok(None),
                    result = async {
                        match limit {
                            None => read.await,
                            Some(duration) => tokio::time::timeout(duration, read).await?,
                        }
                    } => result.map(Some),
                }
            },
            Item::encode,
        ))
    }

    fn ack(&self) {
        if let Some(a) = self.0.lock().unwrap().as_ref() {
            a.reader.acknowledged.store(true, Ordering::Release);
        }
    }

    fn close(&self) {
        // Dropping the sender interrupts in-flight readers, including a
        // blocked synchronous recv from another thread. No device operation.
        self.0.lock().unwrap().take();
    }
}

#[pymethods]
impl Device {
    fn subscribe_status(&self) -> Task {
        let d = self.0.clone();
        Task::object(async move { Ok(Stream::new(Watch::Status(d.subscribe_status().await?))) })
    }
}

#[pymethods]
impl Session {
    fn subscribe_status(&self) -> Task {
        let s = self.0.clone();
        Task::object(async move { Ok(Stream::new(Watch::Status(s.subscribe_status().await?))) })
    }

    fn subscribe_frames(&self) -> Task {
        let s = self.0.clone();
        Task::object(async move { Ok(Stream::new(Watch::Frames(s.subscribe_frames().await?))) })
    }
}
