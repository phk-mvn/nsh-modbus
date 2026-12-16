// src/nsh_api/types.rs

use nsh_core::prelude::*;
use std::time::Duration;

use crate::core::client::ClientOptions as CoreClientOptions;
use crate::core::framing::FramingKind as CoreFramingKind;
use crate::core::register_data::WordOrder as CoreWordOrder;
use crate::error::ExceptionCode as CoreExceptionCode;
use crate::transport::{
    CreateClientOptions as CoreCreateClientOptions, Priority as CorePriority, RsMode as CoreRsMode,
};
use crate::trackers::Direction as CoreDirection;
use crate::trackers::ConnectionErrorType as CoreConnectionErrorType;
#[cfg(feature = "polling")]
use crate::polling::RetryMode as CoreRetryMode;
#[cfg(feature = "emulator")]
use crate::transport::EmulatorRegisterType as CoreEmulatorRegisterType;
#[cfg(feature = "scanner")]
use crate::scanner::ScanProfile as CoreScanProfile;
#[cfg(feature = "schema")]
use crate::schema::{FieldType as CoreFieldType, TableKind as CoreTableKind};

pub(crate) fn to_u8(val: u16, field: &str) -> Result<u8, String> {
    u8::try_from(val).map_err(|_| format!("Invalid {}: {} (must fit 0..=255)", field, val))
}

/// Word and byte order for multi-register values (32-bit / 64-bit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum WordOrder {
    /// Big-endian word order (AB CD), standard Modbus convention.
    #[default]
    BigEndian,
    /// Little-endian word order (CD AB).
    LittleEndian,
    /// Big-endian word order with byte swap (BA DC).
    BigEndianByteSwap,
    /// Little-endian word order with byte swap (DC BA).
    LittleEndianByteSwap,
}

impl From<WordOrder> for CoreWordOrder {
    fn from(value: WordOrder) -> Self {
        match value {
            WordOrder::BigEndian => CoreWordOrder::BigEndian,
            WordOrder::LittleEndian => CoreWordOrder::LittleEndian,
            WordOrder::BigEndianByteSwap => CoreWordOrder::BigEndianByteSwap,
            WordOrder::LittleEndianByteSwap => CoreWordOrder::LittleEndianByteSwap,
        }
    }
}

impl From<CoreWordOrder> for WordOrder {
    fn from(value: CoreWordOrder) -> Self {
        match value {
            CoreWordOrder::BigEndian => WordOrder::BigEndian,
            CoreWordOrder::LittleEndian => WordOrder::LittleEndian,
            CoreWordOrder::BigEndianByteSwap => WordOrder::BigEndianByteSwap,
            CoreWordOrder::LittleEndianByteSwap => WordOrder::LittleEndianByteSwap,
        }
    }
}

/// Physical bus standard or network mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum RsMode {
    /// RS-485 multidrop bus (multiple slaves, RTU framing).
    #[default]
    Rs485,
    /// RS-232 point-to-point serial line (max 1 slave, RTU framing).
    Rs232,
    /// Modbus TCP/IP connection (MBAP framing).
    Tcp,
}

impl From<RsMode> for CoreRsMode {
    fn from(value: RsMode) -> Self {
        match value {
            RsMode::Rs485 => CoreRsMode::Rs485,
            RsMode::Rs232 => CoreRsMode::Rs232,
            RsMode::Tcp => CoreRsMode::Tcp,
        }
    }
}

impl From<CoreRsMode> for RsMode {
    fn from(value: CoreRsMode) -> Self {
        match value {
            CoreRsMode::Rs485 => RsMode::Rs485,
            CoreRsMode::Rs232 => RsMode::Rs232,
            CoreRsMode::Tcp => RsMode::Tcp,
        }
    }
}

/// Serial parity mode for RTU configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum SerialParity {
    /// No parity bit.
    #[default]
    None,
    /// Odd parity bit.
    Odd,
    /// Even parity bit.
    Even,
}

/// Queue execution priority for Modbus requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum Priority {
    /// Immediate priority (urgent writes).
    Immediate,
    /// Normal priority (standard reads/writes).
    #[default]
    Normal,
    /// Background polling priority.
    Polling,
}

impl From<Priority> for CorePriority {
    fn from(value: Priority) -> Self {
        match value {
            Priority::Immediate => CorePriority::Immediate,
            Priority::Normal => CorePriority::Normal,
            Priority::Polling => CorePriority::Polling,
        }
    }
}

/// Client request timeout and retry configuration.
#[derive(Debug, Clone, Default, JsObject)]
#[prop(exact)]
pub struct ClientOptions {
    /// Timeout per individual request attempt in milliseconds (default: 1000).
    pub timeout_ms: Option<u32>,
    /// Number of retries after communication failure (default: 2).
    pub retry_count: Option<u32>,
    /// Delay between retries in milliseconds (default: 100).
    pub retry_delay_ms: Option<u32>,
    /// Optional cumulative timeout across all retries in milliseconds (default: 5000, 0 disables).
    pub total_timeout_ms: Option<u32>,
}

impl From<ClientOptions> for CoreClientOptions {
    fn from(opts: ClientOptions) -> Self {
        let mut def = CoreClientOptions::default();
        if let Some(ms) = opts.timeout_ms {
            def.timeout = Duration::from_millis(ms as u64);
        }
        if let Some(retries) = opts.retry_count {
            def.retry_count = retries;
        }
        if let Some(delay) = opts.retry_delay_ms {
            def.retry_delay = Duration::from_millis(delay as u64);
        }
        if let Some(total) = opts.total_timeout_ms {
            def.total_timeout = if total == 0 {
                None
            } else {
                Some(Duration::from_millis(total as u64))
            };
        }
        def
    }
}

/// Options for creating a managed `ModbusClient` through `TransportController`.
#[derive(Debug, Clone, JsObject)]
#[prop(exact)]
pub struct CreateClientOptions {
    /// Target Modbus slave address (1..=247).
    pub slave_id: u16,
    /// Explicit transport ID. If omitted, controller auto-routes by `rsMode`.
    pub transport_id: Option<String>,
    /// Unique client identifier (auto-generated if omitted).
    pub client_id: Option<String>,
    /// Physical mode used for auto-routing when `transportId` is omitted.
    pub rs_mode: Option<RsMode>,
    /// Allow duplicate slave ID on the same transport port (default: false).
    pub allow_duplicate_slave_id: Option<bool>,
    /// Request timeout and retry options.
    pub client_options: Option<ClientOptions>,
}

impl TryFrom<CreateClientOptions> for CoreCreateClientOptions {
    type Error = String;

    fn try_from(opts: CreateClientOptions) -> Result<Self, Self::Error> {
        let slave_id = to_u8(opts.slave_id, "slaveId")?;
        let mut out = CoreCreateClientOptions::new(slave_id);
        if let Some(tid) = opts.transport_id {
            out = out.transport_id(tid);
        }
        if let Some(cid) = opts.client_id {
            out = out.client_id(cid);
        }
        if let Some(mode) = opts.rs_mode {
            out = out.rs_mode(mode.into());
        }
        if let Some(allow) = opts.allow_duplicate_slave_id {
            out = out.allow_duplicate_slave_id(allow);
        }
        if let Some(co) = opts.client_options {
            out = out.options(co.into());
        }
        Ok(out)
    }
}

/// Connection error details for a transport or device.
#[derive(Debug, Clone, JsObject)]
pub struct ConnectionErrorInfo {
    /// Error category label.
    pub error_type: String,
    /// Human-readable error message.
    pub message: String,
}

/// Diagnostic snapshot of a transport line status.
#[derive(Debug, Clone, JsObject)]
pub struct TransportStatus {
    /// Registered transport ID.
    pub id: String,
    /// Current physical mode.
    pub rs_mode: RsMode,
    /// Whether the transport is connected.
    pub is_connected: bool,
    /// Slave IDs active on this transport.
    pub slave_ids: Vec<u16>,
    /// Number of registered clients bound to this transport.
    pub clients_count: u32,
    /// Last error recorded on this transport, if any.
    #[prop(skip_none)]
    pub last_error: Option<ConnectionErrorInfo>,
}

/// Summary record of a registered client in `TransportController`.
#[derive(Debug, Clone, JsObject)]
pub struct RegisteredClient {
    /// Unique client ID.
    pub client_id: String,
    /// Target Modbus slave ID.
    pub slave_id: u16,
    /// Assigned transport ID.
    pub transport_id: String,
}

/// Protocol framing mode for Modbus communication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum FramingKind {
    /// Modbus RTU framing (Slave ID + PDU + CRC16).
    #[default]
    Rtu,
    /// Modbus TCP framing (7-byte MBAP header + PDU).
    Tcp,
}

impl From<FramingKind> for CoreFramingKind {
    fn from(value: FramingKind) -> Self {
        match value {
            FramingKind::Rtu => CoreFramingKind::Rtu,
            FramingKind::Tcp => CoreFramingKind::Tcp,
        }
    }
}

impl From<CoreFramingKind> for FramingKind {
    fn from(value: CoreFramingKind) -> Self {
        match value {
            CoreFramingKind::Rtu => FramingKind::Rtu,
            CoreFramingKind::Tcp => FramingKind::Tcp,
        }
    }
}

/// Target register/coil table in `SlaveEmulator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum EmulatorRegisterType {
    /// 16-bit read/write holding registers (FC 03 / 06 / 16).
    Holding,
    /// 16-bit read-only input registers (FC 04).
    Input,
    /// 1-bit read/write coils (FC 01 / 05 / 15).
    Coil,
    /// 1-bit read-only discrete inputs (FC 02).
    Discrete,
}

#[cfg(feature = "emulator")]
impl From<EmulatorRegisterType> for CoreEmulatorRegisterType {
    fn from(value: EmulatorRegisterType) -> Self {
        match value {
            EmulatorRegisterType::Holding => CoreEmulatorRegisterType::Holding,
            EmulatorRegisterType::Input => CoreEmulatorRegisterType::Input,
            EmulatorRegisterType::Coil => CoreEmulatorRegisterType::Coil,
            EmulatorRegisterType::Discrete => CoreEmulatorRegisterType::Discrete,
        }
    }
}

/// Standard Modbus protocol exception codes for simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum ExceptionCode {
    /// Function code not supported (0x01).
    IllegalFunction,
    /// Register or coil address out of range (0x02).
    IllegalDataAddress,
    /// Invalid data value (0x03).
    IllegalDataValue,
    /// Unrecoverable slave device failure (0x04).
    SlaveDeviceFailure,
    /// Request accepted and processing in background (0x05).
    Acknowledge,
    /// Slave device is busy (0x06).
    SlaveDeviceBusy,
    /// Memory parity error (0x08).
    MemoryParityError,
    /// Gateway path unavailable (0x0A).
    GatewayPathUnavailable,
    /// Gateway target device failed to respond (0x0B).
    GatewayTargetDeviceFailed,
}

impl From<ExceptionCode> for CoreExceptionCode {
    fn from(value: ExceptionCode) -> Self {
        match value {
            ExceptionCode::IllegalFunction => CoreExceptionCode::IllegalFunction,
            ExceptionCode::IllegalDataAddress => CoreExceptionCode::IllegalDataAddress,
            ExceptionCode::IllegalDataValue => CoreExceptionCode::IllegalDataValue,
            ExceptionCode::SlaveDeviceFailure => CoreExceptionCode::SlaveDeviceFailure,
            ExceptionCode::Acknowledge => CoreExceptionCode::Acknowledge,
            ExceptionCode::SlaveDeviceBusy => CoreExceptionCode::SlaveDeviceBusy,
            ExceptionCode::MemoryParityError => CoreExceptionCode::MemoryParityError,
            ExceptionCode::GatewayPathUnavailable => CoreExceptionCode::GatewayPathUnavailable,
            ExceptionCode::GatewayTargetDeviceFailed => CoreExceptionCode::GatewayTargetDeviceFailed,
        }
    }
}

/// Parameters for automated periodic register simulation in `SlaveEmulator`.
#[derive(Debug, Clone, JsObject)]
#[prop(exact)]
pub struct InfinityChangeParams {
    /// Target register table.
    pub register_type: EmulatorRegisterType,
    /// Target register or coil address.
    pub address: u16,
    /// Minimum simulated value.
    pub min: u16,
    /// Maximum simulated value.
    pub max: u16,
    /// Update interval in milliseconds.
    pub interval_ms: u32,
    /// Increment/decrement step per tick (default: 1).
    pub step: Option<i16>,
}

/// Direction of a captured Modbus frame on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum Direction {
    /// Frame transmitted by the master (request).
    Tx,
    /// Frame received from the slave (response).
    Rx,
}

impl From<CoreDirection> for Direction {
    fn from(value: CoreDirection) -> Self {
        match value {
            CoreDirection::Tx => Direction::Tx,
            CoreDirection::Rx => Direction::Rx,
        }
    }
}

impl From<Direction> for CoreDirection {
    fn from(value: Direction) -> Self {
        match value {
            Direction::Tx => CoreDirection::Tx,
            Direction::Rx => CoreDirection::Rx,
        }
    }
}

/// Captured raw Modbus frame with timestamp, direction, and hex representation.
#[derive(Debug, Clone, JsObject)]
pub struct SniffedFrame {
    /// Unix epoch timestamp in milliseconds when the frame was recorded.
    pub timestamp_ms: f64,
    /// Direction (`"tx"` or `"rx"`).
    pub direction: Direction,
    /// Raw ADU bytes.
    pub data: Vec<u8>,
    /// Uppercase space-separated hex string (e.g. `"01 03 00 00 00 02 C4 0B"`).
    pub hex: String,
}

/// Backoff and retry mode for polling task failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum RetryMode {
    /// Retry delay increases linearly (`backoff * attempt`).
    #[default]
    Linear,
    /// Retry delay increases exponentially (`backoff * 2^(attempt - 1)`).
    Exponential,
    /// No backoff delay between retries.
    None,
}

#[cfg(feature = "polling")]
impl From<RetryMode> for CoreRetryMode {
    fn from(value: RetryMode) -> Self {
        match value {
            RetryMode::Linear => CoreRetryMode::Linear,
            RetryMode::Exponential => CoreRetryMode::Exponential,
            RetryMode::None => CoreRetryMode::None,
        }
    }
}

/// Kind of event emitted by `PollingManager`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum PollingEventKind {
    /// Telemetry registers received successfully.
    Data,
    /// Communication error occurred during polling.
    Error,
}

/// Broadcast event published on polling outcomes.
#[derive(Debug, Clone, JsObject)]
pub struct PollingEvent {
    /// Event kind (`"data"` or `"error"`).
    pub kind: PollingEventKind,
    /// Identifier of the polling task.
    pub task_id: String,
    /// Decoded 16-bit registers when `kind` is `"data"`.
    #[prop(skip_none)]
    pub registers: Option<Vec<u16>>,
    /// Error description when `kind` is `"error"`.
    #[prop(skip_none)]
    pub error: Option<String>,
}

/// Modbus memory table classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum TableKind {
    /// Read/write 16-bit registers (FC 03 / FC 06 / FC 16).
    #[default]
    Holding,
    /// Read-only 16-bit registers (FC 04).
    Input,
    /// Read/write single-bit boolean coils (FC 01 / FC 05 / FC 15).
    Coil,
    /// Read-only single-bit discrete inputs (FC 02).
    Discrete,
}

#[cfg(feature = "schema")]
impl From<TableKind> for CoreTableKind {
    fn from(value: TableKind) -> Self {
        match value {
            TableKind::Holding => CoreTableKind::Holding,
            TableKind::Input => CoreTableKind::Input,
            TableKind::Coil => CoreTableKind::Coil,
            TableKind::Discrete => CoreTableKind::Discrete,
        }
    }
}

#[cfg(feature = "schema")]
impl From<CoreTableKind> for TableKind {
    fn from(value: CoreTableKind) -> Self {
        match value {
            CoreTableKind::Holding => TableKind::Holding,
            CoreTableKind::Input => TableKind::Input,
            CoreTableKind::Coil => TableKind::Coil,
            CoreTableKind::Discrete => TableKind::Discrete,
        }
    }
}

/// Scalar field types for declarative Modbus schemas.
/// (For fixed-length strings and bitmasks, use `addStringField` / `addBitmaskField`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum FieldType {
    /// 1-bit boolean flag.
    Bool,
    /// Unsigned 16-bit integer (1 register).
    U16,
    /// Signed 16-bit integer (1 register).
    I16,
    /// Unsigned 32-bit integer (2 registers).
    U32,
    /// Signed 32-bit integer (2 registers).
    I32,
    /// IEEE 754 32-bit float (2 registers).
    F32,
    /// IEEE 754 64-bit double (4 registers).
    F64,
}

#[cfg(feature = "schema")]
impl From<FieldType> for CoreFieldType {
    fn from(value: FieldType) -> Self {
        match value {
            FieldType::Bool => CoreFieldType::Bool,
            FieldType::U16 => CoreFieldType::U16,
            FieldType::I16 => CoreFieldType::I16,
            FieldType::U32 => CoreFieldType::U32,
            FieldType::I32 => CoreFieldType::I32,
            FieldType::F32 => CoreFieldType::F32,
            FieldType::F64 => CoreFieldType::F64,
        }
    }
}

/// Predefined scanning parameter presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum ScanProfile {
    /// Standard baud rates (9600..115200), shorter padding (5ms).
    #[default]
    Quick,
    /// Broad sweep covering low baud rates down to 1200, padding (10ms).
    Deep,
    /// Custom configuration.
    Custom,
}

#[cfg(feature = "scanner")]
impl From<ScanProfile> for CoreScanProfile {
    fn from(value: ScanProfile) -> Self {
        match value {
            ScanProfile::Quick => CoreScanProfile::Quick,
            ScanProfile::Deep => CoreScanProfile::Deep,
            ScanProfile::Custom => CoreScanProfile::Custom,
        }
    }
}

/// Scan sweep statistics summary.
#[derive(Debug, Clone, JsObject)]
pub struct ScanStats {
    /// Total addresses or hosts probed.
    pub total_probed: u32,
    /// Number of responsive devices discovered.
    pub discovered_count: u32,
    /// Total elapsed scan duration in milliseconds.
    pub duration_ms: u32,
}

/// Information about a Modbus device discovered during a scan.
#[derive(Debug, Clone, JsObject)]
pub struct DiscoveredDevice {
    /// Target description (e.g. `"RTU Slave 5"` or `"192.168.1.50:502 (Unit 1)"`).
    pub target: String,
    /// Responding Modbus slave/unit ID.
    pub slave_id: u16,
    /// Measured communication latency in milliseconds.
    pub latency_ms: u32,
}

/// Aggregate report produced by a `ModbusScanner` sweep.
#[derive(Debug, Clone, JsObject)]
pub struct ScanReport {
    /// List of responsive devices found.
    pub devices: Vec<DiscoveredDevice>,
    /// Total scan duration in milliseconds.
    pub duration_ms: u32,
    /// Scan statistics summary.
    pub stats: ScanStats,
}

/// Categorized connection error types for port and device trackers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum ConnectionErrorType {
    /// Unspecified or unexpected error.
    UnknownError,
    /// Physical port was closed.
    PortClosed,
    /// Request timed out.
    Timeout,
    /// Checksum / CRC mismatch.
    CrcError,
    /// Network connection was lost or reset.
    ConnectionLost,
    /// Target slave device is unreachable / offline.
    DeviceOffline,
    /// Maximum reconnection attempts exceeded.
    MaxReconnect,
    /// Transport was manually disconnected by the user.
    ManualDisconnect,
    /// Transport was destroyed.
    Destroyed,
}

impl From<ConnectionErrorType> for CoreConnectionErrorType {
    fn from(value: ConnectionErrorType) -> Self {
        match value {
            ConnectionErrorType::UnknownError => CoreConnectionErrorType::UnknownError,
            ConnectionErrorType::PortClosed => CoreConnectionErrorType::PortClosed,
            ConnectionErrorType::Timeout => CoreConnectionErrorType::Timeout,
            ConnectionErrorType::CrcError => CoreConnectionErrorType::CrcError,
            ConnectionErrorType::ConnectionLost => CoreConnectionErrorType::ConnectionLost,
            ConnectionErrorType::DeviceOffline => CoreConnectionErrorType::DeviceOffline,
            ConnectionErrorType::MaxReconnect => CoreConnectionErrorType::MaxReconnect,
            ConnectionErrorType::ManualDisconnect => CoreConnectionErrorType::ManualDisconnect,
            ConnectionErrorType::Destroyed => CoreConnectionErrorType::Destroyed,
        }
    }
}

/// Connection state snapshot of an individual Modbus slave device.
#[derive(Debug, Clone, JsObject)]
pub struct DeviceConnectionState {
    /// Slave unit identifier (1..=247).
    pub slave_id: u16,
    /// Whether the device is currently responsive.
    pub is_connected: bool,
    /// Error details if disconnected.
    #[prop(skip_none)]
    pub error: Option<ConnectionErrorInfo>,
    /// Unix epoch timestamp in milliseconds of the last state change.
    pub timestamp_ms: f64,
}

/// Connection state snapshot of a physical port / transport channel.
#[derive(Debug, Clone, JsObject)]
pub struct PortConnectionState {
    /// Whether the physical port/socket is open and healthy.
    pub is_connected: bool,
    /// List of slave device IDs active on this port.
    pub slave_ids: Vec<u16>,
    /// Error details if disconnected.
    #[prop(skip_none)]
    pub error: Option<ConnectionErrorInfo>,
    /// Unix epoch timestamp in milliseconds of the last state change.
    pub timestamp_ms: f64,
}