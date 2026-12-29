use super::{Device, Status, Subscription};
use crate::{InstanceError, OperationError};
use anyhow::Result;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio::sync::watch;

type Sample = Result<Status, Arc<anyhow::Error>>;

#[derive(Debug)]
struct Feed {
    session: Option<String>,
    tx: watch::Sender<Sample>,
}

// A device list and a window share the probe but have different end conditions.
type Feeds = tokio::sync::Mutex<Vec<Feed>>;

#[derive(Clone, Debug, Default)]
pub(crate) struct StatusStreams(Arc<Mutex<HashMap<uuid::Uuid, Weak<Feeds>>>>);

impl StatusStreams {
    fn for_instance(&self, id: uuid::Uuid) -> Arc<Feeds> {
        let mut streams = self.0.lock().unwrap();
        if let Some(feeds) = streams.get(&id).and_then(Weak::upgrade) {
            return feeds;
        }
        streams.retain(|_, feeds| feeds.strong_count() != 0);
        let feeds = Arc::new(Feeds::default());
        streams.insert(id, Arc::downgrade(&feeds));
        feeds
    }
}

impl Device {
    pub(super) async fn watch_status(
        &self,
        session: Option<String>,
    ) -> Result<Subscription<Status>> {
        let feeds = self
            .host
            .status_streams
            .for_instance(self.config.instance_id);
        // Serialize the first sample with concurrent subscribers on this instance only.
        let mut list = feeds.lock().await;
        let start_polling = list.is_empty();
        // A new window can arrive between a restart and the next polling tick.
        let cached = if let Some(feed) = list.first() {
            let active = match &session {
                Some(id) => Some(self.active_in(id)?),
                None => self.active_run()?,
            };
            feed.tx
                .borrow()
                .as_ref()
                .ok()
                .filter(|s| match active {
                    Some(ref run) => {
                        s.device.pid.is_some() && s.session.as_ref() == Some(&run.session)
                    }
                    None => s.device.pid.is_none(),
                })
                .cloned()
        } else {
            None
        };
        let initial = match cached {
            Some(status) => Ok(status),
            None => {
                let fresh = Ok(self.status_for(session.as_deref()).await?);
                list.retain(|feed| feed.publish(&fresh));
                fresh
            }
        };
        if let Some(feed) = list.iter().find(|feed| feed.session == session) {
            return Ok(feed.tx.subscribe());
        }
        let (tx, rx) = watch::channel(initial);
        if start_polling {
            tokio::spawn(self.clone().poll_status(feeds.clone()));
        }
        list.push(Feed { session, tx });
        Ok(rx)
    }

    async fn poll_status(self, feeds: Arc<Feeds>) {
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let mut list = feeds.lock().await;
            list.retain(|feed| feed.tx.receiver_count() != 0);
            if list.is_empty() {
                return;
            }
            // A lone window must never query the worker of a subsequent run.
            let scope = match list.as_slice() {
                [feed] => feed.session.as_deref(),
                _ => None,
            };
            let sample = self.status_for(scope).await.map_err(Arc::new);
            list.retain(|feed| feed.publish(&sample));
            if list.is_empty() {
                return;
            }
        }
    }
}

impl Feed {
    fn publish(&self, sample: &Sample) -> bool {
        let next = match (&self.session, sample) {
            (Some(id), Ok(s)) if s.session.as_ref() != Some(id) => {
                Err(Arc::new(OperationError::changed().into()))
            }
            (Some(_), Ok(s)) if s.device.pid.is_none() => {
                Err(Arc::new(InstanceError::NotRunning.into()))
            }
            _ => sample.clone(),
        };
        let keep = next.is_ok();
        self.tx.send_if_modified(|previous| {
            if let (Ok(old), Ok(new)) = (&mut *previous, &next) {
                if let (Some(a), Some(b)) = (
                    old.probe.as_mut().and_then(|p| p.xring.as_mut()),
                    new.probe.as_ref().and_then(|p| p.xring.as_ref()),
                ) {
                    a.refresh_counters(b);
                }
                if old == new {
                    return false;
                }
            }
            *previous = next;
            true
        });
        keep
    }
}
