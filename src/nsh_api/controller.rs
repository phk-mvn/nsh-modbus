// src/nsh_api/controller.rs

use nsh_core::prelude::*;
use std::time::Duration;

use crate::core::client::ClientOptions as CoreClientOptions;
use crate::nsh_api::client::ModbusClient;
use crate::nsh_api::types::{
    to_u8, ClientOptions, ConnectionErrorInfo, CreateClientOptions, RegisteredClient, RsMode,
    SerialParity, TransportStatus,
};
use crate::runtime::run_on_tokio;
use crate::transport::controller::TransportController as CoreTransportController;
use crate::transport::{
    CreateClientOptions as CoreCreateClientOptions, Priority as CorePriority, RsMode as CoreRsMode,
};
use crate::nsh_api::sniffer::{Subscription, TrafficSniffer};
use crate::nsh_api::types::PollingEvent;
#[cfg(feature = "polling")]
use crate::nsh_api::polling::{
    into_core_task_with_bridge, subscribe_core_polling, PollingManager, PollingTask,
};
#[cfg(feature = "polling")]
use crate::polling::manager::PollingTask as CorePollingTask;
use crate::nsh_api::queue::PortQueueHandle;

/// Central transport controller managing active RTU/TCP sessions and Modbus clients.
#[class]
#[derive(Clone)]
pub struct TransportController {
    pub(crate) inner: CoreTransportController,
}

#[class]
impl TransportController {
    /// Creates a new `TransportController`.
    pub fn new() -> Self {
        Self {
            inner: CoreTransportController::new(),
        }
    }

    /// Creates a `TransportController` configured with a global traffic sniffer capacity.
    pub fn with_sniffer(sniffer_capacity: u32) -> Self {
        Self {
            inner: CoreTransportController::with_sniffer(sniffer_capacity as usize),
        }
    }

    /// Opens and registers a serial RTU port using standard 8N1 settings.
    /// Returns the registered transport ID (same as `path`).
    pub async fn add_rtu(
        this: Instance<Self>,
        path: String,
        baud_rate: u32,
    ) -> Result<String, String> {
        #[cfg(all(feature = "rtu", not(target_arch = "wasm32")))]
        {
            let ctrl = this.with(|s| s.inner.clone());
            run_on_tokio(async move {
                ctrl.add_rtu(path, baud_rate)
                    .await
                    .map_err(|e| e.to_string())
            })
            .await
        }
        #[cfg(not(all(feature = "rtu", not(target_arch = "wasm32"))))]
        {
            let _ = (this, path, baud_rate);
            Err("RTU serial transport is not supported on this target".into())
        }
    }

    /// Opens and registers a serial RTU port with custom ID and serial line settings.
    pub async fn add_rtu_with_config(
        this: Instance<Self>,
        id: String,
        path: String,
        baud_rate: u32,
        data_bits: Option<u16>,
        stop_bits: Option<u16>,
        parity: Option<SerialParity>,
    ) -> Result<(), String> {
        #[cfg(all(feature = "rtu", not(target_arch = "wasm32")))]
        {
            let ctrl = this.with(|s| s.inner.clone());
            let mut config = crate::transport::rtu::RtuConfig::new(path, baud_rate);

            config.data_bits = match data_bits.unwrap_or(8) {
                5 => tokio_serial::DataBits::Five,
                6 => tokio_serial::DataBits::Six,
                7 => tokio_serial::DataBits::Seven,
                8 => tokio_serial::DataBits::Eight,
                other => return Err(format!("Invalid dataBits: {} (expected 5, 6, 7, or 8)", other)),
            };

            config.stop_bits = match stop_bits.unwrap_or(1) {
                1 => tokio_serial::StopBits::One,
                2 => tokio_serial::StopBits::Two,
                other => return Err(format!("Invalid stopBits: {} (expected 1 or 2)", other)),
            };

            config.parity = match parity.unwrap_or_default() {
                SerialParity::None => tokio_serial::Parity::None,
                SerialParity::Odd => tokio_serial::Parity::Odd,
                SerialParity::Even => tokio_serial::Parity::Even,
            };

            run_on_tokio(async move {
                ctrl.add_rtu_transport(id, config)
                    .await
                    .map_err(|e| e.to_string())
            })
            .await
        }
        #[cfg(not(all(feature = "rtu", not(target_arch = "wasm32"))))]
        {
            let _ = (this, id, path, baud_rate, data_bits, stop_bits, parity);
            Err("RTU serial transport is not supported on this target".into())
        }
    }

    /// Connects and registers a Modbus TCP transport. Returns the registered transport ID (`addr`).
    pub async fn add_tcp(this: Instance<Self>, addr: String) -> Result<String, String> {
        #[cfg(all(feature = "tcp", not(target_arch = "wasm32")))]
        {
            let ctrl = this.with(|s| s.inner.clone());
            run_on_tokio(async move {
                ctrl.add_tcp(addr).await.map_err(|e| e.to_string())
            })
            .await
        }
        #[cfg(not(all(feature = "tcp", not(target_arch = "wasm32"))))]
        {
            let _ = (this, addr);
            Err("TCP transport is not supported on this target".into())
        }
    }

    /// Connects and registers a Modbus TCP transport with an explicit session ID.
    pub async fn add_tcp_with_id(
        this: Instance<Self>,
        id: String,
        addr: String,
    ) -> Result<(), String> {
        #[cfg(all(feature = "tcp", not(target_arch = "wasm32")))]
        {
            let ctrl = this.with(|s| s.inner.clone());
            run_on_tokio(async move {
                ctrl.add_tcp_transport(id, addr)
                    .await
                    .map_err(|e| e.to_string())
            })
            .await
        }
        #[cfg(not(all(feature = "tcp", not(target_arch = "wasm32"))))]
        {
            let _ = (this, id, addr);
            Err("TCP transport is not supported on this target".into())
        }
    }

    /// Registers a `SlaveEmulator` as a transport session under `id`.
    #[cfg(feature = "emulator")]
    pub async fn add_emulator(
        this: Instance<Self>,
        id: String,
        emulator: Instance<crate::nsh_api::emulator::SlaveEmulator>,
        queue_capacity: Option<u32>,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        let (framing, emu) = emulator.with(|e| (e.framing, e.inner.clone()));
        let cap = queue_capacity.unwrap_or(100) as usize;
        run_on_tokio(async move {
            ctrl.add_transport(id, framing, emu, cap)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Registers a `SlaveEmulator` with a dedicated `TrafficSniffer` under `id`.
    #[cfg(feature = "emulator")]
    pub async fn add_emulator_with_sniffer(
        this: Instance<Self>,
        id: String,
        emulator: Instance<crate::nsh_api::emulator::SlaveEmulator>,
        queue_capacity: Option<u32>,
        sniffer: Option<Instance<TrafficSniffer>>,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        let (framing, emu) = emulator.with(|e| (e.framing, e.inner.clone()));
        let core_sniffer = sniffer.map(|s| s.with(|sn| sn.inner.clone()));
        let cap = queue_capacity.unwrap_or(100) as usize;
        run_on_tokio(async move {
            ctrl.add_transport_with_sniffer(id, framing, emu, cap, core_sniffer)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Retrieves the `PortQueueHandle` for a registered transport session.
    pub async fn get_queue(
        this: Instance<Self>,
        id: String,
    ) -> Result<PortQueueHandle, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move { ctrl.get_queue(&id).await.map_err(|e| e.to_string()) })
            .await
            .map(PortQueueHandle::from)
    }

    /// Creates a `ModbusClient` bound to `transportId` and `slaveId`.
    pub async fn create_client(
        this: Instance<Self>,
        transport_id: String,
        slave_id: u16,
        options: Option<ClientOptions>,
    ) -> Result<ModbusClient, String> {
        let slave_id = to_u8(slave_id, "slaveId")?;
        let ctrl = this.with(|s| s.inner.clone());
        let opts: CoreClientOptions = options.map(Into::into).unwrap_or_default();
        run_on_tokio(async move {
            ctrl.create_client(&transport_id, slave_id, opts)
                .await
                .map_err(|e| e.to_string())
        })
        .await
        .map(ModbusClient::from)
    }

    /// Creates a fully managed `ModbusClient` with RS-mode checks, client IDs, and auto-routing.
    pub async fn create_managed_client(
        this: Instance<Self>,
        options: CreateClientOptions,
    ) -> Result<ModbusClient, String> {
        let ctrl = this.with(|s| s.inner.clone());
        let opts: CoreCreateClientOptions = options.try_into()?;
        run_on_tokio(async move {
            ctrl.create_managed_client(opts)
                .await
                .map_err(|e| e.to_string())
        })
        .await
        .map(ModbusClient::from)
    }

    /// Sets the physical RS mode (e.g. `"rs232"` or `"rs485"`) on a transport session.
    pub async fn set_rs_mode(
        this: Instance<Self>,
        transport_id: String,
        mode: RsMode,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        let rs_mode: CoreRsMode = mode.into();
        run_on_tokio(async move {
            ctrl.set_rs_mode(&transport_id, rs_mode)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Retrieves a managed client by its unique `clientId`.
    pub async fn get_client(
        this: Instance<Self>,
        client_id: String,
    ) -> Result<ModbusClient, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.get_client(&client_id)
                .await
                .ok_or_else(|| format!("Client '{}' not found", client_id))
        })
        .await
        .map(ModbusClient::from)
    }

    /// Lists all registered clients, optionally filtered by `transportId`.
    pub async fn list_clients(
        this: Instance<Self>,
        transport_id: Option<String>,
    ) -> Vec<RegisteredClient> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.list_clients(transport_id.as_deref())
                .await
                .into_iter()
                .map(|c| RegisteredClient {
                    client_id: c.client_id,
                    slave_id: c.slave_id as u16,
                    transport_id: c.transport_id,
                })
                .collect()
        })
        .await
    }

    /// Removes a client from the registry by `clientId`.
    pub async fn remove_client(this: Instance<Self>, client_id: String) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.remove_client(&client_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Reassigns an existing client to a new slave ID.
    pub async fn reassign_client(
        this: Instance<Self>,
        client_id: String,
        new_slave_id: u16,
        allow_duplicate: Option<bool>,
    ) -> Result<(), String> {
        let new_slave_id = to_u8(new_slave_id, "newSlaveId")?;
        let ctrl = this.with(|s| s.inner.clone());
        let allow = allow_duplicate.unwrap_or(false);
        run_on_tokio(async move {
            ctrl.reassign_client(&client_id, new_slave_id, allow)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Directly transmits raw bytes to a transport's port queue with immediate priority.
    pub async fn write_to_port(
        this: Instance<Self>,
        transport_id: String,
        raw_frame: Vec<u8>,
        timeout_ms: u32,
    ) -> Result<Vec<u8>, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            let queue = ctrl.get_queue(&transport_id).await.map_err(|e| e.to_string())?;
            queue
                .send_frame(
                    raw_frame,
                    CorePriority::Immediate,
                    Duration::from_millis(timeout_ms as u64),
                )
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Returns a diagnostic status snapshot for the given transport.
    pub async fn get_status(
        this: Instance<Self>,
        transport_id: String,
    ) -> Result<TransportStatus, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            let status = ctrl.get_status(&transport_id).await.map_err(|e| e.to_string())?;
            Ok(TransportStatus {
                id: status.id,
                rs_mode: status.rs_mode.into(),
                is_connected: status.is_connected,
                slave_ids: status.slave_ids.into_iter().map(|id| id as u16).collect(),
                clients_count: status.clients_count as u32,
                last_error: status.last_error.map(|e| ConnectionErrorInfo {
                    error_type: e.error_type.to_string(),
                    message: e.message,
                }),
            })
        })
        .await
    }

    /// Returns the number of currently active / connected transports.
    pub async fn get_active_transport_count(this: Instance<Self>) -> u32 {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move { ctrl.get_active_transport_count().await as u32 }).await
    }

    /// Pauses request queue processing on the specified transport.
    pub async fn pause_transport(this: Instance<Self>, id: String) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move { ctrl.pause_transport(&id).await.map_err(|e| e.to_string()) }).await
    }

    /// Resumes request queue processing on the specified transport.
    pub async fn resume_transport(this: Instance<Self>, id: String) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move { ctrl.resume_transport(&id).await.map_err(|e| e.to_string()) }).await
    }

    /// Closes and removes a registered transport session.
    pub async fn remove_transport(this: Instance<Self>, id: String) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move { ctrl.remove_transport(&id).await.map_err(|e| e.to_string()) }).await
    }

    /// Lists all registered transport session IDs.
    pub async fn list_transports(this: Instance<Self>) -> Vec<String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move { ctrl.list_transports().await }).await
    }

    /// Returns the global `TrafficSniffer` if the controller was created with `withSniffer`.
    pub async fn sniffer(this: Instance<Self>) -> Result<TrafficSniffer, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.sniffer()
                .await
                .map(TrafficSniffer::from)
                .ok_or_else(|| "TrafficSniffer is not enabled on this TransportController (use TransportController.withSniffer)".into())
        })
        .await
    }

    /// Retrieves the `PollingManager` bound to `transportId`.
    #[cfg(feature = "polling")]
    pub async fn get_polling_manager(
        this: Instance<Self>,
        transport_id: String,
    ) -> Result<PollingManager, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.get_polling_manager(&transport_id)
                .await
                .map(PollingManager::from)
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Registers a `PollingTask` on the specified transport session.
    #[cfg(feature = "polling")]
    pub async fn add_polling_task(
        this: Instance<Self>,
        transport_id: String,
        task: Instance<PollingTask>,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        let task_def = task.with(|t| t.clone());
        let core_task = into_core_task_with_bridge(task_def);
        run_on_tokio(async move {
            ctrl.add_polling_task(&transport_id, core_task)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Schedules recurring holding register polling on `transportId`.
    #[cfg(feature = "polling")]
    pub async fn poll_holding_registers(
        this: Instance<Self>,
        transport_id: String,
        client: Instance<ModbusClient>,
        task_id: String,
        address: u16,
        quantity: u16,
        interval_ms: u32,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        let client_inner = client.with(|c| c.inner.clone());
        let task = CorePollingTask::new(
            task_id,
            Duration::from_millis(interval_ms as u64),
            move || {
                let c = client_inner.clone();
                async move { c.read_holding_registers(address, quantity).await }
            },
        );
        run_on_tokio(async move {
            ctrl.add_polling_task(&transport_id, task)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Schedules recurring input register polling on `transportId`.
    #[cfg(feature = "polling")]
    pub async fn poll_input_registers(
        this: Instance<Self>,
        transport_id: String,
        client: Instance<ModbusClient>,
        task_id: String,
        address: u16,
        quantity: u16,
        interval_ms: u32,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        let client_inner = client.with(|c| c.inner.clone());
        let task = CorePollingTask::new(
            task_id,
            Duration::from_millis(interval_ms as u64),
            move || {
                let c = client_inner.clone();
                async move { c.read_input_registers(address, quantity).await }
            },
        );
        run_on_tokio(async move {
            ctrl.add_polling_task(&transport_id, task)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Subscribes to polling events emitted on the specified transport session.
    #[cfg(feature = "polling")]
    pub async fn subscribe_polling(
        this: Instance<Self>,
        transport_id: String,
        #[args(event)] on_event: Callback<PollingEvent>,
    ) -> Result<Subscription, String> {
        let ctrl = this.with(|s| s.inner.clone());
        let poller = run_on_tokio(async move {
            ctrl.get_polling_manager(&transport_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await?;
        Ok(subscribe_core_polling(&poller, on_event))
    }

    /// Pauses an active polling task by ID on the specified transport.
    #[cfg(feature = "polling")]
    pub async fn pause_polling(
        this: Instance<Self>,
        transport_id: String,
        task_id: String,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.pause_polling(&transport_id, &task_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Resumes a paused polling task by ID on the specified transport.
    #[cfg(feature = "polling")]
    pub async fn resume_polling(
        this: Instance<Self>,
        transport_id: String,
        task_id: String,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.resume_polling(&transport_id, &task_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Restarts a polling task on the specified transport.
    #[cfg(feature = "polling")]
    pub async fn restart_polling(
        this: Instance<Self>,
        transport_id: String,
        task_id: String,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.restart_polling(&transport_id, &task_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Dynamically updates a polling task's interval in milliseconds.
    #[cfg(feature = "polling")]
    pub async fn set_polling_interval_ms(
        this: Instance<Self>,
        transport_id: String,
        task_id: String,
        interval_ms: u32,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.set_polling_interval(
                &transport_id,
                &task_id,
                Duration::from_millis(interval_ms as u64),
            )
            .await
            .map_err(|e| e.to_string())
        })
        .await
    }

    /// Returns `true` if the specified polling task is currently running.
    #[cfg(feature = "polling")]
    pub async fn is_polling_running(
        this: Instance<Self>,
        transport_id: String,
        task_id: String,
    ) -> Result<bool, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.is_polling_running(&transport_id, &task_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Returns `true` if the specified polling task is currently paused.
    #[cfg(feature = "polling")]
    pub async fn is_polling_paused(
        this: Instance<Self>,
        transport_id: String,
        task_id: String,
    ) -> Result<bool, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.is_polling_paused(&transport_id, &task_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Returns `true` if a polling task with the given ID exists on the transport.
    #[cfg(feature = "polling")]
    pub async fn has_polling_task(
        this: Instance<Self>,
        transport_id: String,
        task_id: String,
    ) -> Result<bool, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.has_polling_task(&transport_id, &task_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Lists all polling task IDs registered on the specified transport.
    #[cfg(feature = "polling")]
    pub async fn get_polling_task_ids(
        this: Instance<Self>,
        transport_id: String,
    ) -> Result<Vec<String>, String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.get_polling_task_ids(&transport_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Pauses all polling tasks on the specified transport.
    #[cfg(feature = "polling")]
    pub async fn pause_all_polling(
        this: Instance<Self>,
        transport_id: String,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.pause_all_polling(&transport_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Resumes all paused polling tasks on the specified transport.
    #[cfg(feature = "polling")]
    pub async fn resume_all_polling(
        this: Instance<Self>,
        transport_id: String,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.resume_all_polling(&transport_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Stops and removes all polling tasks on the specified transport.
    #[cfg(feature = "polling")]
    pub async fn stop_all_polling(
        this: Instance<Self>,
        transport_id: String,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.stop_all_polling(&transport_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Alias for `stopAllPolling`.
    #[cfg(feature = "polling")]
    pub async fn clear_all_polling(
        this: Instance<Self>,
        transport_id: String,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.clear_all_polling(&transport_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Removes an individual polling task by ID on the specified transport.
    #[cfg(feature = "polling")]
    pub async fn remove_polling_task(
        this: Instance<Self>,
        transport_id: String,
        task_id: String,
    ) -> Result<(), String> {
        let ctrl = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            ctrl.remove_polling_task(&transport_id, &task_id)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }
}