// src/nsh_api/trackers.rs

use nsh_core::prelude::*;
use std::time::{Duration, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot};

use crate::nsh_api::sniffer::Subscription;
use crate::nsh_api::types::{
    to_u8, ConnectionErrorInfo, ConnectionErrorType, DeviceConnectionState, PortConnectionState,
};
use crate::runtime::run_on_tokio;
use crate::trackers::{
    ConnectionErrorType as CoreConnectionErrorType,
    DeviceConnectionTracker as CoreDeviceConnectionTracker,
    PortConnectionTracker as CorePortConnectionTracker,
};

fn system_time_to_ms(t: std::time::SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// Tracks online/offline states of individual Modbus slave devices with debounce logic.
#[class]
#[derive(Clone)]
pub struct DeviceConnectionTracker {
    pub(crate) inner: CoreDeviceConnectionTracker,
}

impl From<CoreDeviceConnectionTracker> for DeviceConnectionTracker {
    fn from(inner: CoreDeviceConnectionTracker) -> Self {
        Self { inner }
    }
}

#[class]
impl DeviceConnectionTracker {
    /// Creates a new `DeviceConnectionTracker` with the given debounce duration in ms (default: 500).
    pub fn new(debounce_ms: Option<u32>) -> Self {
        let d = Duration::from_millis(debounce_ms.unwrap_or(500) as u64);
        Self {
            inner: CoreDeviceConnectionTracker::new(d),
        }
    }

    /// Attaches a state change handler and immediately dispatches current device states.
    pub async fn set_handler(
        this: Instance<Self>,
        #[args(slave_id, is_connected, error)] handler: Callback<(
            u16,
            bool,
            Option<ConnectionErrorInfo>,
        )>,
    ) -> Subscription {
        let tracker = this.with(|t| t.inner.clone());
        let (tx, mut rx) =
            mpsc::unbounded_channel::<(u16, bool, Option<ConnectionErrorInfo>)>();
        let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();

        run_on_tokio(async move {
            tracker
                .set_handler(move |slave_id, is_connected, err| {
                    let err_info = err.map(|e| ConnectionErrorInfo {
                        error_type: e.error_type.to_string(),
                        message: e.message.clone(),
                    });
                    let _ = tx.send((slave_id as u16, is_connected, err_info));
                })
                .await;
        })
        .await;

        spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut cancel_rx => break,
                    item = rx.recv() => {
                        match item {
                            Some(ev) => handler.post(ev),
                            None => break,
                        }
                    }
                }
            }
        });

        Subscription::new(cancel_tx)
    }

    /// Removes the active state change handler.
    pub async fn remove_handler(this: Instance<Self>) {
        let tracker = this.with(|t| t.inner.clone());
        run_on_tokio(async move {
            tracker.remove_handler().await;
        })
        .await
    }

    /// Marks a slave device as connected and cancels pending disconnect debounce timers.
    pub async fn notify_connected(this: Instance<Self>, slave_id: u16) -> Result<(), String> {
        let slave_id = to_u8(slave_id, "slaveId")?;
        let tracker = this.with(|t| t.inner.clone());
        run_on_tokio(async move {
            tracker.notify_connected(slave_id).await;
        })
        .await;
        Ok(())
    }

    /// Schedules a debounced disconnection notification for a slave device.
    pub async fn notify_disconnected(
        this: Instance<Self>,
        slave_id: u16,
        error_type: ConnectionErrorType,
        message: String,
    ) -> Result<(), String> {
        let slave_id = to_u8(slave_id, "slaveId")?;
        let tracker = this.with(|t| t.inner.clone());
        let err_type: CoreConnectionErrorType = error_type.into();
        run_on_tokio(async move {
            tracker.notify_disconnected(slave_id, err_type, message).await;
        })
        .await;
        Ok(())
    }

    /// Returns the current tracked state of `slaveId`, or `null` if untracked.
    pub async fn get_state(
        this: Instance<Self>,
        slave_id: u16,
    ) -> Result<Option<DeviceConnectionState>, String> {
        let slave_id = to_u8(slave_id, "slaveId")?;
        let tracker = this.with(|t| t.inner.clone());
        Ok(run_on_tokio(async move { tracker.get_state(slave_id).await })
            .await
            .map(|s| DeviceConnectionState {
                slave_id: s.slave_id as u16,
                is_connected: s.is_connected,
                error: s.error.map(|e| ConnectionErrorInfo {
                    error_type: e.error_type.to_string(),
                    message: e.message,
                }),
                timestamp_ms: system_time_to_ms(s.timestamp),
            }))
    }

    /// Returns all slave IDs currently marked as connected.
    pub async fn get_connected_slave_ids(this: Instance<Self>) -> Vec<u16> {
        let tracker = this.with(|t| t.inner.clone());
        run_on_tokio(async move {
            tracker
                .get_connected_slave_ids()
                .await
                .into_iter()
                .map(|id| id as u16)
                .collect()
        })
        .await
    }
}

/// Tracks online/offline state of a physical communication port with debounce logic.
#[class]
#[derive(Clone)]
pub struct PortConnectionTracker {
    pub(crate) inner: CorePortConnectionTracker,
}

#[class]
impl PortConnectionTracker {
    /// Creates a new `PortConnectionTracker` with the given debounce duration in ms (default: 300).
    pub fn new(debounce_ms: Option<u32>) -> Self {
        let d = Duration::from_millis(debounce_ms.unwrap_or(300) as u64);
        Self {
            inner: CorePortConnectionTracker::new(d),
        }
    }

    /// Attaches a state change handler and immediately dispatches the current port state.
    pub async fn set_handler(
        this: Instance<Self>,
        #[args(is_connected, slave_ids, error)] handler: Callback<(
            bool,
            Vec<u16>,
            Option<ConnectionErrorInfo>,
        )>,
    ) -> Subscription {
        let tracker = this.with(|t| t.inner.clone());
        let (tx, mut rx) =
            mpsc::unbounded_channel::<(bool, Vec<u16>, Option<ConnectionErrorInfo>)>();
        let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();

        run_on_tokio(async move {
            tracker
                .set_handler(move |is_connected, slave_ids, err| {
                    let slaves = slave_ids.iter().map(|&id| id as u16).collect();
                    let err_info = err.map(|e| ConnectionErrorInfo {
                        error_type: e.error_type.to_string(),
                        message: e.message.clone(),
                    });
                    let _ = tx.send((is_connected, slaves, err_info));
                })
                .await;
        })
        .await;

        spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut cancel_rx => break,
                    item = rx.recv() => {
                        match item {
                            Some(ev) => handler.post(ev),
                            None => break,
                        }
                    }
                }
            }
        });

        Subscription::new(cancel_tx)
    }

    /// Removes the active state change handler.
    pub async fn remove_handler(this: Instance<Self>) {
        let tracker = this.with(|t| t.inner.clone());
        run_on_tokio(async move {
            tracker.remove_handler().await;
        })
        .await
    }

    /// Marks the port as connected with the given active slave IDs.
    pub async fn notify_connected(
        this: Instance<Self>,
        slave_ids: Vec<u16>,
    ) -> Result<(), String> {
        let mut slaves = Vec::with_capacity(slave_ids.len());
        for id in slave_ids {
            slaves.push(to_u8(id, "slaveId")?);
        }
        let tracker = this.with(|t| t.inner.clone());
        run_on_tokio(async move {
            tracker.notify_connected(slaves).await;
        })
        .await;
        Ok(())
    }

    /// Schedules a debounced port disconnection notification.
    pub async fn notify_disconnected(
        this: Instance<Self>,
        error_type: ConnectionErrorType,
        message: String,
    ) {
        let tracker = this.with(|t| t.inner.clone());
        let err_type: CoreConnectionErrorType = error_type.into();
        run_on_tokio(async move {
            tracker.notify_disconnected(err_type, message).await;
        })
        .await
    }

    /// Returns a snapshot of the current port connection state.
    pub async fn get_state(this: Instance<Self>) -> PortConnectionState {
        let tracker = this.with(|t| t.inner.clone());
        let s = run_on_tokio(async move { tracker.get_state().await }).await;
        PortConnectionState {
            is_connected: s.is_connected,
            slave_ids: s.slave_ids.into_iter().map(|id| id as u16).collect(),
            error: s.error.map(|e| ConnectionErrorInfo {
                error_type: e.error_type.to_string(),
                message: e.message,
            }),
            timestamp_ms: system_time_to_ms(s.timestamp),
        }
    }
}