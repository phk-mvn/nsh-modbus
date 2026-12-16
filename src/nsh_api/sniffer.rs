// src/nsh_api/sniffer.rs

use nsh_core::prelude::*;
use std::time::UNIX_EPOCH;
use tokio::sync::{mpsc, oneshot};

use crate::nsh_api::types::{Direction, SniffedFrame};
use crate::runtime::runtime;
use crate::trackers::sniffer::{
    Direction as CoreDirection, SniffedFrame as CoreSniffedFrame, TrafficSniffer as CoreTrafficSniffer,
};

/// Handle for cancelling an active event subscription.
#[class(interface)]
pub struct Subscription {
    cancel_tx: Option<oneshot::Sender<()>>,
}

impl Subscription {
    pub(crate) fn new(cancel_tx: oneshot::Sender<()>) -> Self {
        Self {
            cancel_tx: Some(cancel_tx),
        }
    }
}

#[class]
impl Subscription {
    /// Cancels the subscription and stops invoking the callback.
    pub fn unsubscribe(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
    }
}

pub(crate) fn to_js_sniffed_frame(frame: CoreSniffedFrame) -> SniffedFrame {
    let timestamp_ms = frame
        .timestamp
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    let hex = frame.to_hex_string();
    SniffedFrame {
        timestamp_ms,
        direction: frame.direction.into(),
        data: frame.data,
        hex,
    }
}

/// Passive traffic sniffer capturing raw transmitted and received Modbus frames.
#[class]
#[derive(Clone)]
pub struct TrafficSniffer {
    pub(crate) inner: CoreTrafficSniffer,
}

impl From<CoreTrafficSniffer> for TrafficSniffer {
    fn from(inner: CoreTrafficSniffer) -> Self {
        Self { inner }
    }
}

#[class]
impl TrafficSniffer {
    /// Creates a new `TrafficSniffer` with the specified broadcast channel capacity (default: 256).
    pub fn new(capacity: Option<u32>) -> Self {
        Self {
            inner: CoreTrafficSniffer::new(capacity.unwrap_or(256) as usize),
        }
    }

    /// Records a raw Modbus frame into the sniffer stream.
    pub fn record(&self, direction: Direction, data: Vec<u8>) {
        let dir: CoreDirection = direction.into();
        self.inner.record(dir, &data);
    }

    /// Subscribes to the live stream of captured frames.
    pub fn subscribe(
        &self,
        #[args(frame)] on_frame: Callback<SniffedFrame>,
        cx: CallCx,
    ) -> Subscription {
        let mut rx = self.inner.subscribe();
        let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
        let (tx, mut mpsc_rx) = mpsc::unbounded_channel::<SniffedFrame>();

        runtime().spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut cancel_rx => break,
                    res = rx.recv() => {
                        match res {
                            Ok(frame) => {
                                if tx.send(to_js_sniffed_frame(frame)).is_err() {
                                    break;
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            }
        });

        cx.start(async move {
            while let Some(frame) = mpsc_rx.recv().await {
                on_frame.post(frame);
            }
        });

        Subscription::new(cancel_tx)
    }
}