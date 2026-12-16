// src/nsh_api/client.rs

use nsh_core::prelude::*;
use tokio::sync::{mpsc, oneshot};

use crate::core::client::{ClientOptions as CoreClientOptions, ModbusClient as CoreModbusClient};
use crate::nsh_api::register_data::RegisterData;
use crate::nsh_api::sniffer::Subscription;
use crate::nsh_api::types::{to_u8, ClientOptions, ConnectionErrorInfo, Priority};
use crate::runtime::run_on_tokio;
use crate::transport::Priority as CorePriority;
use crate::core::framing::FramingKind as CoreFramingKind;
use crate::nsh_api::queue::PortQueueHandle;
use crate::nsh_api::sniffer::TrafficSniffer;
use crate::nsh_api::trackers::DeviceConnectionTracker;
use crate::nsh_api::types::FramingKind;

/// High-level asynchronous Modbus client targeting a specific slave/unit ID.
#[class]
#[derive(Clone)]
pub struct ModbusClient {
    pub(crate) inner: CoreModbusClient,
    #[cfg(feature = "plugin")]
    plugin_fn_names: Vec<String>,
    #[cfg(feature = "plugin")]
    plugin_build_callbacks: Vec<Callback<Vec<u8>, Vec<u8>>>,
    #[cfg(feature = "plugin")]
    plugin_parse_callbacks: Vec<Callback<Vec<u8>, Vec<u8>>>,
}

impl From<CoreModbusClient> for ModbusClient {
    fn from(inner: CoreModbusClient) -> Self {
        Self {
            inner,
            #[cfg(feature = "plugin")]
            plugin_fn_names: Vec::new(),
            #[cfg(feature = "plugin")]
            plugin_build_callbacks: Vec::new(),
            #[cfg(feature = "plugin")]
            plugin_parse_callbacks: Vec::new(),
        }
    }
}

#[class]
impl ModbusClient {
    /// Connects directly to a serial RTU port and creates a client.
    pub async fn rtu(
        path: String,
        baud_rate: u32,
        slave_id: u16,
        options: Option<ClientOptions>,
    ) -> Result<Self, String> {
        #[cfg(all(feature = "rtu", not(target_arch = "wasm32")))]
        {
            let slave_id = to_u8(slave_id, "slaveId")?;
            let opts: CoreClientOptions = options.map(Into::into).unwrap_or_default();
            run_on_tokio(async move {
                let config = crate::transport::rtu::RtuConfig::new(path, baud_rate);
                CoreModbusClient::rtu(config, slave_id, opts).map_err(|e| e.to_string())
            })
            .await
            .map(Self::from)
        }
        #[cfg(not(all(feature = "rtu", not(target_arch = "wasm32"))))]
        {
            let _ = (path, baud_rate, slave_id, options);
            Err("RTU serial transport is not supported on this target".into())
        }
    }

    /// Connects directly to a Modbus TCP server and creates a client.
    pub async fn tcp(
        addr: String,
        slave_id: u16,
        options: Option<ClientOptions>,
    ) -> Result<Self, String> {
        #[cfg(all(feature = "tcp", not(target_arch = "wasm32")))]
        {
            let slave_id = to_u8(slave_id, "slaveId")?;
            let opts: CoreClientOptions = options.map(Into::into).unwrap_or_default();
            run_on_tokio(async move {
                CoreModbusClient::tcp(addr, slave_id, opts)
                    .await
                    .map_err(|e| e.to_string())
            })
            .await
            .map(Self::from)
        }
        #[cfg(not(all(feature = "tcp", not(target_arch = "wasm32"))))]
        {
            let _ = (addr, slave_id, options);
            Err("TCP transport is not supported on this target".into())
        }
    }

    /// Creates a `ModbusClient` backed directly by a `SlaveEmulator`.
    #[cfg(feature = "emulator")]
    pub async fn from_emulator(
        emulator: Instance<crate::nsh_api::emulator::SlaveEmulator>,
        options: Option<ClientOptions>,
    ) -> Result<Self, String> {
        let (slave_id, framing, emu) =
            emulator.with(|e| (e.slave_id, e.framing, e.inner.clone()));
        let opts: CoreClientOptions = options.map(Into::into).unwrap_or_default();
        run_on_tokio(async move {
            CoreModbusClient::from_transport(slave_id, framing, emu, opts)
                .map_err(|e| e.to_string())
        })
        .await
        .map(Self::from)
    }

    /// Connects directly to a serial RTU port with an optional `TrafficSniffer`.
    pub async fn rtu_with_sniffer(
        path: String,
        baud_rate: u32,
        slave_id: u16,
        sniffer: Option<Instance<TrafficSniffer>>,
        options: Option<ClientOptions>,
    ) -> Result<Self, String> {
        #[cfg(all(feature = "rtu", not(target_arch = "wasm32")))]
        {
            let slave_id = to_u8(slave_id, "slaveId")?;
            let core_sniffer = sniffer.map(|s| s.with(|sn| sn.inner.clone()));
            let opts: CoreClientOptions = options.map(Into::into).unwrap_or_default();
            run_on_tokio(async move {
                let config = crate::transport::rtu::RtuConfig::new(path, baud_rate);
                CoreModbusClient::rtu_with_sniffer(config, slave_id, core_sniffer, opts)
                    .map_err(|e| e.to_string())
            })
            .await
            .map(Self::from)
        }
        #[cfg(not(all(feature = "rtu", not(target_arch = "wasm32"))))]
        {
            let _ = (path, baud_rate, slave_id, sniffer, options);
            Err("RTU serial transport is not supported on this target".into())
        }
    }

    /// Connects directly to a Modbus TCP server with an optional `TrafficSniffer`.
    pub async fn tcp_with_sniffer(
        addr: String,
        slave_id: u16,
        sniffer: Option<Instance<TrafficSniffer>>,
        options: Option<ClientOptions>,
    ) -> Result<Self, String> {
        #[cfg(all(feature = "tcp", not(target_arch = "wasm32")))]
        {
            let slave_id = to_u8(slave_id, "slaveId")?;
            let core_sniffer = sniffer.map(|s| s.with(|sn| sn.inner.clone()));
            let opts: CoreClientOptions = options.map(Into::into).unwrap_or_default();
            run_on_tokio(async move {
                CoreModbusClient::tcp_with_sniffer(addr, slave_id, core_sniffer, opts)
                    .await
                    .map_err(|e| e.to_string())
            })
            .await
            .map(Self::from)
        }
        #[cfg(not(all(feature = "tcp", not(target_arch = "wasm32"))))]
        {
            let _ = (addr, slave_id, sniffer, options);
            Err("TCP transport is not supported on this target".into())
        }
    }

    /// Creates a `ModbusClient` backed by a `SlaveEmulator` with an optional `TrafficSniffer`.
    #[cfg(feature = "emulator")]
    pub async fn from_emulator_with_sniffer(
        emulator: Instance<crate::nsh_api::emulator::SlaveEmulator>,
        sniffer: Option<Instance<TrafficSniffer>>,
        options: Option<ClientOptions>,
    ) -> Result<Self, String> {
        let (slave_id, framing, emu) =
            emulator.with(|e| (e.slave_id, e.framing, e.inner.clone()));
        let core_sniffer = sniffer.map(|s| s.with(|sn| sn.inner.clone()));
        let opts: CoreClientOptions = options.map(Into::into).unwrap_or_default();
        run_on_tokio(async move {
            CoreModbusClient::with_sniffer(slave_id, framing, emu, core_sniffer, opts)
                .map_err(|e| e.to_string())
        })
        .await
        .map(Self::from)
    }

    /// Creates a `ModbusClient` bound to an existing `PortQueueHandle`.
    pub fn from_queue(
        slave_id: u16,
        framing: FramingKind,
        queue: &PortQueueHandle,
        options: Option<ClientOptions>,
    ) -> Result<Self, String> {
        let slave_id = to_u8(slave_id, "slaveId")?;
        let framing_kind: CoreFramingKind = framing.into();
        let opts: CoreClientOptions = options.map(Into::into).unwrap_or_default();
        CoreModbusClient::new(slave_id, framing_kind, queue.inner.clone(), opts)
            .map(Self::from)
            .map_err(|e| e.to_string())
    }

    /// Returns the client's internal `DeviceConnectionTracker`.
    #[getter]
    pub fn device_tracker(&self) -> DeviceConnectionTracker {
        DeviceConnectionTracker::from(self.inner.device_tracker().clone())
    }

    /// Target Modbus slave/unit ID (1..=247).
    #[getter]
    pub fn slave_id(&self) -> u16 {
        self.inner.slave_id() as u16
    }

    /// Updates the Modbus slave address for subsequent requests.
    pub fn set_slave_id(&self, new_slave_id: u16) -> Result<(), String> {
        let id = to_u8(new_slave_id, "newSlaveId")?;
        self.inner
            .set_slave_id_shared(id)
            .map_err(|e| e.to_string())
    }

    /// Attaches a device connection state callback invoked when connection is lost or restored.
    pub async fn set_device_state_handler(
        this: Instance<Self>,
        #[args(slave_id, is_connected, error)] handler: Callback<(
            u16,
            bool,
            Option<ConnectionErrorInfo>,
        )>,
    ) -> Subscription {
        let client = this.with(|s| s.inner.clone());
        let (tx, mut rx) =
            mpsc::unbounded_channel::<(u16, bool, Option<ConnectionErrorInfo>)>();
        let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();

        run_on_tokio(async move {
            client
                .set_device_state_handler(move |slave_id, is_connected, err| {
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

    /// Reads consecutive holding registers (FC 03) starting at `address`.
    pub async fn read_holding_registers(
        this: Instance<Self>,
        address: u16,
        quantity: u16,
    ) -> Result<RegisterData, String> {
        let client = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            client
                .read_holding_registers(address, quantity)
                .await
                .map_err(|e| e.to_string())
        })
        .await
        .map(RegisterData::from)
    }

    /// Reads consecutive input registers (FC 04) starting at `address`.
    pub async fn read_input_registers(
        this: Instance<Self>,
        address: u16,
        quantity: u16,
    ) -> Result<RegisterData, String> {
        let client = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            client
                .read_input_registers(address, quantity)
                .await
                .map_err(|e| e.to_string())
        })
        .await
        .map(RegisterData::from)
    }

    /// Reads consecutive coils (FC 01) starting at `address`.
    pub async fn read_coils(
        this: Instance<Self>,
        address: u16,
        quantity: u16,
    ) -> Result<Vec<bool>, String> {
        let client = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            client
                .read_coils(address, quantity)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Reads consecutive discrete inputs (FC 02) starting at `address`.
    pub async fn read_discrete_inputs(
        this: Instance<Self>,
        address: u16,
        quantity: u16,
    ) -> Result<Vec<bool>, String> {
        let client = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            client
                .read_discrete_inputs(address, quantity)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Writes a single coil (FC 05) at `address`. Returns the echoed boolean state.
    pub async fn write_single_coil(
        this: Instance<Self>,
        address: u16,
        value: bool,
    ) -> Result<bool, String> {
        let client = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            client
                .write_single_coil(address, value)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Writes a single 16-bit holding register (FC 06) at `address`. Returns the echoed value.
    pub async fn write_single_register(
        this: Instance<Self>,
        address: u16,
        value: u16,
    ) -> Result<u16, String> {
        let client = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            client
                .write_single_register(address, value)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Writes multiple consecutive coils (FC 15 / 0x0F). Returns the written coil count.
    pub async fn write_multiple_coils(
        this: Instance<Self>,
        address: u16,
        values: Vec<bool>,
    ) -> Result<u16, String> {
        let client = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            client
                .write_multiple_coils(address, values)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Writes multiple consecutive 16-bit registers (FC 16 / 0x10). Returns the written register count.
    pub async fn write_multiple_registers(
        this: Instance<Self>,
        address: u16,
        values: Vec<u16>,
    ) -> Result<u16, String> {
        let client = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            client
                .write_multiple_registers(address, &values)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Sends a raw Modbus PDU and returns the response PDU bytes.
    pub async fn raw_exchange(
        this: Instance<Self>,
        pdu: Vec<u8>,
        priority: Option<Priority>,
    ) -> Result<Vec<u8>, String> {
        let client = this.with(|s| s.inner.clone());
        let prio: CorePriority = priority.unwrap_or_default().into();
        run_on_tokio(async move {
            client
                .raw_exchange(&pdu, prio)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Sends a raw Modbus PDU with optional fire-and-forget mode (`ignoreNoResponse`).
    pub async fn raw_exchange_opt(
        this: Instance<Self>,
        pdu: Vec<u8>,
        priority: Option<Priority>,
        ignore_no_response: Option<bool>,
    ) -> Result<Vec<u8>, String> {
        let client = this.with(|s| s.inner.clone());
        let prio: CorePriority = priority.unwrap_or_default().into();
        let ignore = ignore_no_response.unwrap_or(false);
        run_on_tokio(async move {
            client
                .raw_exchange_opt(&pdu, prio, ignore)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Registers custom function handlers from a `ModbusPlugin` on this client.
    #[cfg(feature = "plugin")]
    pub fn use_plugin(&mut self, plugin: &crate::nsh_api::plugin::ModbusPlugin) {
        for ((name, build_cb), parse_cb) in plugin
            .fn_names
            .iter()
            .zip(plugin.build_callbacks.iter())
            .zip(plugin.parse_callbacks.iter())
        {
            if let Some(pos) = self.plugin_fn_names.iter().position(|n| n == name) {
                self.plugin_build_callbacks[pos] = build_cb.clone();
                self.plugin_parse_callbacks[pos] = parse_cb.clone();
            } else {
                self.plugin_fn_names.push(name.clone());
                self.plugin_build_callbacks.push(build_cb.clone());
                self.plugin_parse_callbacks.push(parse_cb.clone());
            }
        }
    }

    /// Executes a custom Modbus function registered via `usePlugin`.
    #[cfg(feature = "plugin")]
    pub async fn execute_custom_function(
        this: Instance<Self>,
        function_name: String,
        args: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let (client, build_cb, parse_cb) = this.with(|s| {
            let pos = s
                .plugin_fn_names
                .iter()
                .position(|n| n == &function_name)
                .ok_or_else(|| {
                    format!(
                        "Custom function '{}' is not registered. Register the plugin first using usePlugin().",
                        function_name
                    )
                })?;
            Ok::<_, String>((
                s.inner.clone(),
                s.plugin_build_callbacks[pos].clone(),
                s.plugin_parse_callbacks[pos].clone(),
            ))
        })?;

        let req_pdu = build_cb.call_async(args).await?;
        let resp_pdu = run_on_tokio(async move {
            client
                .raw_exchange(&req_pdu, CorePriority::Normal)
                .await
                .map_err(|e| e.to_string())
        })
        .await?;
        parse_cb.call_async(resp_pdu).await
    }
}