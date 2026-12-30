//! Data-plane operations stay on the supervisor of this exact session.
use crate::{
    host::Session,
    task::{Task, parse},
};
use emulator::hardware::audio::{AudioCursor, PcmFormat};
use pyo3::{IntoPyObjectExt, prelude::*, types::PyBytes};
use pythonize::pythonize;

#[pymethods]
impl Session {
    fn peripherals(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.peripherals().await })
    }

    fn display_status(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.display_status().await })
    }

    fn haptic_status(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.haptic_status().await })
    }

    fn optical_status(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.optical().status().await })
    }

    fn enqueue_samples(&self, words: Vec<u32>) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.optical().enqueue_samples(&words).await })
    }

    fn set_signal(&self, rate_hz: u32, samples: Vec<u32>) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.optical().set_signal(rate_hz, &samples).await })
    }

    fn clear_signal(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.optical().clear_signal().await })
    }

    fn audio_status(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.audio().status().await })
    }

    fn feed_microphone(&self, rate: u32, channels: u8, bits: u8, pcm: &[u8]) -> Task {
        let s = self.0.clone();
        let format = PcmFormat {
            sample_rate_hz: rate,
            channels,
            bits,
        };
        let pcm = pcm.to_vec();
        Task::data(async move { s.audio().feed_microphone(format, &pcm).await })
    }

    fn clear_microphone(&self) -> Task {
        let s = self.0.clone();
        Task::data(async move { s.audio().clear_microphone().await })
    }

    fn set_capture(&self, port: &Bound<'_, PyAny>, enabled: bool) -> PyResult<Task> {
        let s = self.0.clone();
        let port = parse(port)?;
        Ok(Task::data(async move {
            s.audio().set_capture(port, enabled).await
        }))
    }

    fn playback_since(&self, port: &Bound<'_, PyAny>, cursor: &Bound<'_, PyAny>) -> PyResult<Task> {
        let s = self.0.clone();
        let port = parse(port)?;
        let cursor: Option<AudioCursor> = parse(cursor)?;
        Ok(Task::map(
            async move { s.audio().playback_since(port, cursor.as_ref()).await },
            |py, block| {
                // PCM goes straight to bytes rather than through a Python list of integers.
                let meta = pythonize(
                    py,
                    &(block.format, block.first, block.next, block.lost_frames),
                )?;
                (meta, PyBytes::new(py, &block.pcm)).into_py_any(py)
            },
        ))
    }
}
