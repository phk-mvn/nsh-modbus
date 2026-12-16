// src/nsh_api/queue.rs

use nsh_core::prelude::*;
use std::time::Duration;

use crate::nsh_api::sniffer::TrafficSniffer;
use crate::nsh_api::types::Priority;
use crate::runtime::run_on_tokio;
use crate::transport::queue::{PortQueueHandle as CorePortQueueHandle, Priority as CorePriority};

/// Thread-safe handle to the priority-serialized background port queue actor.
#[class]
#[derive(Clone)]
pub struct PortQueueHandle {
    pub(crate) inner: CorePortQueueHandle,
}

impl From<CorePortQueueHandle> for PortQueueHandle {
    fn from(inner: CorePortQueueHandle) -> Self {
        Self { inner }
    }
}

#[class]
impl PortQueueHandle {
    /// Creates a `PortQueueHandle` wrapping a `SlaveEmulator` with an optional `TrafficSniffer`.
    #[cfg(feature = "emulator")]
    pub async fn from_emulator(
        emulator: Instance<crate::nsh_api::emulator::SlaveEmulator>,
        queue_capacity: Option<u32>,
        sniffer: Option<Instance<TrafficSniffer>>,
    ) -> Self {
        let emu = emulator.with(|e| e.inner.clone());
        let cap = queue_capacity.unwrap_or(50) as usize;
        let core_sniffer = sniffer.map(|s| s.with(|sn| sn.inner.clone()));
        let handle = run_on_tokio(async move {
            CorePortQueueHandle::with_sniffer(emu, cap, core_sniffer)
        })
        .await;
        Self { inner: handle }
    }

    /// Submits a raw ADU frame and awaits the response frame.
    pub async fn send_frame(
        this: Instance<Self>,
        frame: Vec<u8>,
        priority: Option<Priority>,
        timeout_ms: u32,
    ) -> Result<Vec<u8>, String> {
        let q = this.with(|s| s.inner.clone());
        let prio: CorePriority = priority.unwrap_or_default().into();
        let timeout = Duration::from_millis(timeout_ms as u64);
        run_on_tokio(async move {
            q.send_frame(frame, prio, timeout)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Submits a raw ADU frame with optional fire-and-forget (`ignoreNoResponse`).
    pub async fn send_frame_opt(
        this: Instance<Self>,
        frame: Vec<u8>,
        priority: Option<Priority>,
        timeout_ms: u32,
        ignore_no_response: Option<bool>,
    ) -> Result<Vec<u8>, String> {
        let q = this.with(|s| s.inner.clone());
        let prio: CorePriority = priority.unwrap_or_default().into();
        let timeout = Duration::from_millis(timeout_ms as u64);
        let ignore = ignore_no_response.unwrap_or(false);
        run_on_tokio(async move {
            q.send_frame_opt(frame, prio, timeout, ignore)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Pauses request processing on the queue (new requests fail with `ScanActive`).
    pub async fn pause(this: Instance<Self>) -> Result<(), String> {
        let q = this.with(|s| s.inner.clone());
        run_on_tokio(async move { q.pause().await.map_err(|e| e.to_string()) }).await
    }

    /// Resumes request processing on the queue.
    pub async fn resume(this: Instance<Self>) -> Result<(), String> {
        let q = this.with(|s| s.inner.clone());
        run_on_tokio(async move { q.resume().await.map_err(|e| e.to_string()) }).await
    }

    /// Closes the underlying transport and terminates the queue actor.
    pub async fn close(this: Instance<Self>) -> Result<(), String> {
        let q = this.with(|s| s.inner.clone());
        run_on_tokio(async move { q.close().await.map_err(|e| e.to_string()) }).await
    }
}