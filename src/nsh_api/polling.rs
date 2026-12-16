// src/nsh_api/polling.rs

use nsh_core::prelude::*;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

use crate::core::client::ModbusClient as CoreModbusClient;
use crate::core::register_data::RegisterData as CoreRegisterData;
use crate::error::ModbusError;
use crate::nsh_api::client::ModbusClient;
use crate::nsh_api::register_data::RegisterData;
use crate::nsh_api::sniffer::Subscription;
use crate::nsh_api::types::{PollingEvent, PollingEventKind, RetryMode};
use crate::polling::manager::{
    PollingEvent as CorePollingEvent, PollingManager as CorePollingManager,
    PollingTask as CorePollingTask,
};
use crate::runtime::{run_on_tokio, runtime};

#[derive(Clone)]
enum NativePollKind {
    HoldingRegisters {
        client: CoreModbusClient,
        address: u16,
        quantity: u16,
    },
    InputRegisters {
        client: CoreModbusClient,
        address: u16,
        quantity: u16,
    },
}

enum PollBridgeCmd {
    ShouldRun(oneshot::Sender<bool>),
    RunAction {
        index: usize,
        reply: oneshot::Sender<crate::error::Result<CoreRegisterData>>,
    },
    OnRetry {
        error: String,
        action_index: u32,
        retry_attempt: u32,
        ack: oneshot::Sender<()>,
    },
    OnStateChange {
        is_healthy: bool,
        ack: oneshot::Sender<()>,
    },
    OnData(CoreRegisterData),
    OnError(String),
}

/// Configurable definition of a periodic polling task.
#[class]
#[derive(Clone)]
pub struct PollingTask {
    id: String,
    interval_ms: u32,
    priority: u32,
    actions: Vec<Callback<(), Vec<u16>>>,
    native_actions: Vec<NativePollKind>,
    on_data: Option<Callback<RegisterData>>,
    on_error: Option<Callback<String>>,
    on_retry: Option<Callback<(String, u32, u32)>>,
    on_state_change: Option<Callback<bool>>,
    should_run: Option<Callback<(), bool>>,
    retry_mode: RetryMode,
    max_retries: u32,
    backoff_delay_ms: u32,
    immediate: bool,
}

#[class]
impl PollingTask {
    /// Creates a new periodic polling task from a synchronous register-producing callback.
    pub fn new(id: String, interval_ms: u32, action: Callback<(), Vec<u16>>) -> Self {
        Self {
            id,
            interval_ms,
            priority: 10,
            actions: vec![action],
            native_actions: Vec::new(),
            on_data: None,
            on_error: None,
            on_retry: None,
            on_state_change: None,
            should_run: None,
            retry_mode: RetryMode::Linear,
            max_retries: 3,
            backoff_delay_ms: 1000,
            immediate: false,
        }
    }

    /// Creates a polling task that periodically reads holding registers (FC 03) via `client`.
    pub fn read_holding_registers(
        id: String,
        interval_ms: u32,
        client: &ModbusClient,
        address: u16,
        quantity: u16,
    ) -> Self {
        Self {
            id,
            interval_ms,
            priority: 10,
            actions: Vec::new(),
            native_actions: vec![NativePollKind::HoldingRegisters {
                client: client.inner.clone(),
                address,
                quantity,
            }],
            on_data: None,
            on_error: None,
            on_retry: None,
            on_state_change: None,
            should_run: None,
            retry_mode: RetryMode::Linear,
            max_retries: 3,
            backoff_delay_ms: 1000,
            immediate: false,
        }
    }

    /// Creates a polling task that periodically reads input registers (FC 04) via `client`.
    pub fn read_input_registers(
        id: String,
        interval_ms: u32,
        client: &ModbusClient,
        address: u16,
        quantity: u16,
    ) -> Self {
        Self {
            id,
            interval_ms,
            priority: 10,
            actions: Vec::new(),
            native_actions: vec![NativePollKind::InputRegisters {
                client: client.inner.clone(),
                address,
                quantity,
            }],
            on_data: None,
            on_error: None,
            on_retry: None,
            on_state_change: None,
            should_run: None,
            retry_mode: RetryMode::Linear,
            max_retries: 3,
            backoff_delay_ms: 1000,
            immediate: false,
        }
    }

    /// Unique identifier for this polling task.
    #[getter]
    pub fn id(&self) -> String {
        self.id.clone()
    }

    /// Base interval between poll ticks in milliseconds.
    #[getter]
    pub fn interval_ms(&self) -> u32 {
        self.interval_ms
    }

    /// Appends an additional holding-register read action executed sequentially in the same poll tick.
    pub fn add_read_holding_registers(
        this: Instance<Self>,
        client: &ModbusClient,
        address: u16,
        quantity: u16,
    ) -> Instance<Self> {
        let c = client.inner.clone();
        this.with_mut(|t| {
            t.native_actions.push(NativePollKind::HoldingRegisters {
                client: c,
                address,
                quantity,
            });
        });
        this
    }

    /// Appends an additional input-register read action executed sequentially in the same poll tick.
    pub fn add_read_input_registers(
        this: Instance<Self>,
        client: &ModbusClient,
        address: u16,
        quantity: u16,
    ) -> Instance<Self> {
        let c = client.inner.clone();
        this.with_mut(|t| {
            t.native_actions.push(NativePollKind::InputRegisters {
                client: c,
                address,
                quantity,
            });
        });
        this
    }

    /// Appends an additional synchronous action executed sequentially in the same poll tick.
    pub fn add_action(this: Instance<Self>, action: Callback<(), Vec<u16>>) -> Instance<Self> {
        this.with_mut(|t| t.actions.push(action));
        this
    }

    /// Attaches a predicate deciding whether the task should run on a tick.
    pub fn should_run(this: Instance<Self>, pred: Callback<(), bool>) -> Instance<Self> {
        this.with_mut(|t| t.should_run = Some(pred));
        this
    }

    /// Sets the retry backoff strategy (`"linear"`, `"exponential"`, or `"none"`).
    pub fn retry_mode(this: Instance<Self>, mode: RetryMode) -> Instance<Self> {
        this.with_mut(|t| t.retry_mode = mode);
        this
    }

    /// Attaches a callback invoked when data is successfully received.
    pub fn on_data(
        this: Instance<Self>,
        #[args(data)] handler: Callback<RegisterData>,
    ) -> Instance<Self> {
        this.with_mut(|t| t.on_data = Some(handler));
        this
    }

    /// Attaches a callback invoked when polling fails.
    pub fn on_error(
        this: Instance<Self>,
        #[args(error)] handler: Callback<String>,
    ) -> Instance<Self> {
        this.with_mut(|t| t.on_error = Some(handler));
        this
    }

    /// Attaches a callback invoked on each retry attempt.
    pub fn on_retry(
        this: Instance<Self>,
        #[args(error, action_index, retry_attempt)] handler: Callback<(String, u32, u32)>,
    ) -> Instance<Self> {
        this.with_mut(|t| t.on_retry = Some(handler));
        this
    }

    /// Attaches a callback invoked when the task transitions between healthy and failing states.
    pub fn on_state_change(
        this: Instance<Self>,
        #[args(is_healthy)] handler: Callback<bool>,
    ) -> Instance<Self> {
        this.with_mut(|t| t.on_state_change = Some(handler));
        this
    }

    /// Sets the numerical priority (lower values mean higher priority).
    pub fn priority(this: Instance<Self>, priority: u32) -> Instance<Self> {
        this.with_mut(|t| t.priority = priority);
        this
    }

    /// Sets the maximum retry attempts per poll cycle.
    pub fn max_retries(this: Instance<Self>, retries: u32) -> Instance<Self> {
        this.with_mut(|t| t.max_retries = retries);
        this
    }

    /// Sets the base backoff delay in milliseconds when errors occur.
    pub fn backoff_delay_ms(this: Instance<Self>, delay_ms: u32) -> Instance<Self> {
        this.with_mut(|t| t.backoff_delay_ms = delay_ms);
        this
    }

    /// Sets whether the task executes immediately upon registration.
    pub fn immediate(this: Instance<Self>, immediate: bool) -> Instance<Self> {
        this.with_mut(|t| t.immediate = immediate);
        this
    }
}

pub(crate) fn into_core_task_with_bridge(task: PollingTask) -> CorePollingTask {
    let needs_bridge = !task.actions.is_empty()
        || task.should_run.is_some()
        || task.on_data.is_some()
        || task.on_error.is_some()
        || task.on_retry.is_some()
        || task.on_state_change.is_some();

    let (cmd_tx_opt, cmd_rx_opt) = if needs_bridge {
        let (tx, rx) = mpsc::unbounded_channel::<PollBridgeCmd>();
        (Some(tx), Some(rx))
    } else {
        (None, None)
    };

    let js_action_count = task.actions.len();
    let native_actions = task.native_actions;
    let has_should_run = task.should_run.is_some();
    let has_on_data = task.on_data.is_some();
    let has_on_error = task.on_error.is_some();
    let has_on_retry = task.on_retry.is_some();
    let has_on_state_change = task.on_state_change.is_some();

    if let Some(mut cmd_rx) = cmd_rx_opt {
        let actions = task.actions;
        let on_data = task.on_data;
        let on_error = task.on_error;
        let on_retry = task.on_retry;
        let on_state_change = task.on_state_change;
        let should_run = task.should_run;

        spawn(async move {
            while let Some(cmd) = cmd_rx.recv().await {
                match cmd {
                    PollBridgeCmd::ShouldRun(reply) => {
                        let allow = if let Some(ref sr) = should_run {
                            sr.call_async(()).await.unwrap_or(false)
                        } else {
                            true
                        };
                        let _ = reply.send(allow);
                    }
                    PollBridgeCmd::RunAction { index, reply } => {
                        let res = if let Some(act) = actions.get(index) {
                            match act.call_async(()).await {
                                Ok(regs) => Ok(CoreRegisterData::new(regs)),
                                Err(msg) => Err(ModbusError::InvalidFrame(msg)),
                            }
                        } else {
                            Err(ModbusError::InvalidFrame("Missing polling action".into()))
                        };
                        let _ = reply.send(res);
                    }
                    PollBridgeCmd::OnRetry {
                        error,
                        action_index,
                        retry_attempt,
                        ack,
                    } => {
                        if let Some(ref cb) = on_retry {
                            cb.post((error, action_index, retry_attempt));
                        }
                        let _ = ack.send(());
                    }
                    PollBridgeCmd::OnStateChange { is_healthy, ack } => {
                        if let Some(ref cb) = on_state_change {
                            cb.post(is_healthy);
                        }
                        let _ = ack.send(());
                    }
                    PollBridgeCmd::OnData(data) => {
                        if let Some(ref cb) = on_data {
                            cb.post(RegisterData::from(data));
                        }
                    }
                    PollBridgeCmd::OnError(err) => {
                        if let Some(ref cb) = on_error {
                            cb.post(err);
                        }
                    }
                }
            }
        });
    }

    let make_native_action = |kind: NativePollKind| {
        move || {
            let kind = kind.clone();
            async move {
                match kind {
                    NativePollKind::HoldingRegisters {
                        client,
                        address,
                        quantity,
                    } => client.read_holding_registers(address, quantity).await,
                    NativePollKind::InputRegisters {
                        client,
                        address,
                        quantity,
                    } => client.read_input_registers(address, quantity).await,
                }
            }
        }
    };

    let make_js_action = |idx: usize, tx: mpsc::UnboundedSender<PollBridgeCmd>| {
        move || {
            let tx = tx.clone();
            async move {
                let (reply_tx, reply_rx) = oneshot::channel();
                tx.send(PollBridgeCmd::RunAction {
                    index: idx,
                    reply: reply_tx,
                })
                .map_err(|_| ModbusError::NotConnected("Polling JS bridge closed".into()))?;
                reply_rx
                    .await
                    .map_err(|_| ModbusError::NotConnected("Polling JS action dropped".into()))?
            }
        }
    };

    let interval = Duration::from_millis(task.interval_ms as u64);
    let mut core_task = if let Some(first_native) = native_actions.first().cloned() {
        let mut ct = CorePollingTask::new(task.id, interval, make_native_action(first_native));
        for extra in native_actions.into_iter().skip(1) {
            ct = ct.add_action(make_native_action(extra));
        }
        if let Some(ref tx) = cmd_tx_opt {
            for idx in 0..js_action_count {
                ct = ct.add_action(make_js_action(idx, tx.clone()));
            }
        }
        ct
    } else if let Some(ref tx) = cmd_tx_opt {
        let mut ct = CorePollingTask::new(task.id, interval, make_js_action(0, tx.clone()));
        for idx in 1..js_action_count {
            ct = ct.add_action(make_js_action(idx, tx.clone()));
        }
        ct
    } else {
        CorePollingTask::new(task.id, interval, || async {
            Ok(CoreRegisterData::new(Vec::new()))
        })
    };

    core_task = core_task
        .priority(task.priority)
        .retry_mode(task.retry_mode.into())
        .max_retries(task.max_retries as usize)
        .backoff_delay(Duration::from_millis(task.backoff_delay_ms as u64))
        .immediate(task.immediate);

    if let Some(cmd_tx) = cmd_tx_opt {
        if has_should_run {
            let tx = cmd_tx.clone();
            core_task.should_run_async = Some(Arc::new(move || {
                let tx = tx.clone();
                Box::pin(async move {
                    let (reply_tx, reply_rx) = oneshot::channel();
                    if tx.send(PollBridgeCmd::ShouldRun(reply_tx)).is_err() {
                        return false;
                    }
                    reply_rx.await.unwrap_or(false)
                })
            }));
        }

        if has_on_data {
            let tx = cmd_tx.clone();
            core_task = core_task.on_data(move |data| {
                let _ = tx.send(PollBridgeCmd::OnData(data));
            });
        }

        if has_on_error {
            let tx = cmd_tx.clone();
            core_task = core_task.on_error(move |err| {
                let _ = tx.send(PollBridgeCmd::OnError(err.to_string()));
            });
        }

        if has_on_retry {
            let tx = cmd_tx.clone();
            core_task = core_task.on_retry(move |err, action_idx, attempt| {
                let (ack_tx, _ack_rx) = oneshot::channel();
                let _ = tx.send(PollBridgeCmd::OnRetry {
                    error: err.to_string(),
                    action_index: action_idx as u32,
                    retry_attempt: attempt as u32,
                    ack: ack_tx,
                });
            });
        }

        if has_on_state_change {
            let tx = cmd_tx;
            core_task = core_task.on_state_change(move |healthy| {
                let (ack_tx, _ack_rx) = oneshot::channel();
                let _ = tx.send(PollBridgeCmd::OnStateChange {
                    is_healthy: healthy,
                    ack: ack_tx,
                });
            });
        }
    }

    core_task
}

pub(crate) fn subscribe_core_polling(
    poller: &CorePollingManager,
    on_event: Callback<PollingEvent>,
) -> Subscription {
    let mut rx = poller.subscribe();
    let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
    let (tx, mut mpsc_rx) = mpsc::unbounded_channel::<PollingEvent>();

    runtime().spawn(async move {
        loop {
            tokio::select! {
                _ = &mut cancel_rx => break,
                res = rx.recv() => {
                    match res {
                        Ok(CorePollingEvent::Data { task_id, data }) => {
                            let ev = PollingEvent {
                                kind: PollingEventKind::Data,
                                task_id,
                                registers: Some(data.into_vec()),
                                error: None,
                            };
                            if tx.send(ev).is_err() {
                                break;
                            }
                        }
                        Ok(CorePollingEvent::Error { task_id, error }) => {
                            let ev = PollingEvent {
                                kind: PollingEventKind::Error,
                                task_id,
                                registers: None,
                                error: Some(error),
                            };
                            if tx.send(ev).is_err() {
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

    spawn(async move {
        while let Some(ev) = mpsc_rx.recv().await {
            on_event.post(ev);
        }
    });

    Subscription::new(cancel_tx)
}

/// Thread-safe manager coordinating concurrent polling tasks and event broadcasting.
#[class]
#[derive(Clone)]
pub struct PollingManager {
    pub(crate) inner: CorePollingManager,
}

impl From<CorePollingManager> for PollingManager {
    fn from(inner: CorePollingManager) -> Self {
        Self { inner }
    }
}

#[class]
impl PollingManager {
    /// Creates a new `PollingManager` with the given broadcast channel capacity (default: 256).
    pub fn new(event_capacity: Option<u32>) -> Self {
        Self {
            inner: CorePollingManager::new(event_capacity.unwrap_or(256) as usize),
        }
    }

    /// Sets the minimum inter-task pause delay in milliseconds.
    pub async fn set_inter_task_delay_ms(this: Instance<Self>, delay_ms: u32) {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            pm.set_inter_task_delay(Duration::from_millis(delay_ms as u64))
                .await;
        })
        .await
    }

    /// Returns the configured inter-task pause delay in milliseconds.
    pub async fn inter_task_delay_ms(this: Instance<Self>) -> u32 {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.inter_task_delay().await.as_millis() as u32 }).await
    }

    /// Spawns and registers a `PollingTask`.
    pub async fn add_task(this: Instance<Self>, task: Instance<PollingTask>) -> Result<(), String> {
        let pm = this.with(|s| s.inner.clone());
        let task_def = task.with(|t| t.clone());
        let core_task = into_core_task_with_bridge(task_def);
        run_on_tokio(async move { pm.add_task(core_task).await.map_err(|e| e.to_string()) }).await
    }

    /// Schedules recurring holding register polling using a `ModbusClient`.
    pub async fn poll_holding_registers(
        this: Instance<Self>,
        client: Instance<ModbusClient>,
        id: String,
        address: u16,
        quantity: u16,
        interval_ms: u32,
    ) -> Result<(), String> {
        let pm = this.with(|s| s.inner.clone());
        let client_inner = client.with(|c| c.inner.clone());
        let task = CorePollingTask::new(id, Duration::from_millis(interval_ms as u64), move || {
            let c = client_inner.clone();
            async move { c.read_holding_registers(address, quantity).await }
        });
        run_on_tokio(async move { pm.add_task(task).await.map_err(|e| e.to_string()) }).await
    }

    /// Schedules recurring input register polling using a `ModbusClient`.
    pub async fn poll_input_registers(
        this: Instance<Self>,
        client: Instance<ModbusClient>,
        id: String,
        address: u16,
        quantity: u16,
        interval_ms: u32,
    ) -> Result<(), String> {
        let pm = this.with(|s| s.inner.clone());
        let client_inner = client.with(|c| c.inner.clone());
        let task = CorePollingTask::new(id, Duration::from_millis(interval_ms as u64), move || {
            let c = client_inner.clone();
            async move { c.read_input_registers(address, quantity).await }
        });
        run_on_tokio(async move { pm.add_task(task).await.map_err(|e| e.to_string()) }).await
    }

    /// Pauses an active polling task by ID.
    pub async fn pause_task(this: Instance<Self>, id: String) -> Result<(), String> {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.pause_task(&id).await.map_err(|e| e.to_string()) }).await
    }

    /// Resumes a paused polling task by ID.
    pub async fn resume_task(this: Instance<Self>, id: String) -> Result<(), String> {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.resume_task(&id).await.map_err(|e| e.to_string()) }).await
    }

    /// Restarts a polling task with its original configuration.
    pub async fn restart_task(this: Instance<Self>, id: String) -> Result<(), String> {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.restart_task(&id).await.map_err(|e| e.to_string()) }).await
    }

    /// Dynamically updates the interval of an active polling task in milliseconds.
    pub async fn set_task_interval_ms(
        this: Instance<Self>,
        id: String,
        interval_ms: u32,
    ) -> Result<(), String> {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            pm.set_task_interval(&id, Duration::from_millis(interval_ms as u64))
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Returns `true` if the task is registered and not paused.
    pub async fn is_task_running(this: Instance<Self>, id: String) -> bool {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.is_task_running(&id).await }).await
    }

    /// Returns `true` if the task is currently paused.
    pub async fn is_task_paused(this: Instance<Self>, id: String) -> bool {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.is_task_paused(&id).await }).await
    }

    /// Returns `true` if a task with the given ID exists.
    pub async fn has_task(this: Instance<Self>, id: String) -> bool {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.has_task(&id).await }).await
    }

    /// Lists all registered polling task IDs.
    pub async fn get_task_ids(this: Instance<Self>) -> Vec<String> {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.get_task_ids().await }).await
    }

    /// Pauses all polling tasks.
    pub async fn pause_all(this: Instance<Self>) {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.pause_all().await }).await
    }

    /// Resumes all paused polling tasks.
    pub async fn resume_all(this: Instance<Self>) {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.resume_all().await }).await
    }

    /// Alias for `pauseAll`.
    pub async fn pause_all_tasks(this: Instance<Self>) {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.pause_all_tasks().await }).await
    }

    /// Alias for `resumeAll`.
    pub async fn resume_all_tasks(this: Instance<Self>) {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.resume_all_tasks().await }).await
    }

    /// Stops and removes all polling tasks.
    pub async fn stop_all_tasks(this: Instance<Self>) {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.stop_all_tasks().await }).await
    }

    /// Clears and terminates all registered polling tasks.
    pub async fn clear_all(this: Instance<Self>) {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.clear_all().await }).await
    }

    /// Removes and terminates a polling task by ID.
    pub async fn remove_task(this: Instance<Self>, id: String) -> Result<(), String> {
        let pm = this.with(|s| s.inner.clone());
        run_on_tokio(async move { pm.remove_task(&id).await.map_err(|e| e.to_string()) }).await
    }

    /// Subscribes to the broadcast stream of polling events.
    pub async fn subscribe(
        this: Instance<Self>,
        #[args(event)] on_event: Callback<PollingEvent>,
    ) -> Subscription {
        let pm = this.with(|s| s.inner.clone());
        subscribe_core_polling(&pm, on_event)
    }
}