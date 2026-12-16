// src/nsh_api/mod.rs

use nsh_core::prelude::*;

pub mod client;
pub mod controller;
#[cfg(feature = "emulator")]
pub mod emulator;
pub mod register_data;
pub mod types;
#[cfg(feature = "polling")]
pub mod polling;
pub mod sniffer;
#[cfg(feature = "scanner")]
pub mod scanner;
#[cfg(feature = "schema")]
pub mod schema;
#[cfg(feature = "plugin")]
pub mod plugin;
pub mod queue;
pub mod trackers;

pub use queue::PortQueueHandle;
pub use trackers::{DeviceConnectionTracker, PortConnectionTracker};
#[cfg(feature = "plugin")]
pub use plugin::ModbusPlugin;
#[cfg(feature = "scanner")]
pub use scanner::ModbusScanner;
#[cfg(feature = "schema")]
pub use schema::{BoundSchema, DeviceSchema, SchemaGroup};
#[cfg(feature = "polling")]
pub use polling::{PollingManager, PollingTask};
pub use sniffer::{Subscription, TrafficSniffer};
pub use client::ModbusClient;
pub use controller::TransportController;
#[cfg(feature = "emulator")]
pub use emulator::SlaveEmulator;
pub use register_data::RegisterData;

/// Utility functions for Modbus RTU/TCP calculations and helpers.
#[module]
pub struct ModbusUtils;

#[module]
impl ModbusUtils {
    /// Calculates the recommended adaptive RTU timeout in milliseconds for a given baud rate.
    pub fn calculate_adaptive_timeout_ms(baud_rate: u32, padding_ms: u32) -> u32 {
        #[cfg(feature = "scanner")]
        {
            crate::scanner::calculate_adaptive_timeout(baud_rate, padding_ms).as_millis() as u32
        }
        #[cfg(not(feature = "scanner"))]
        {
            let _ = (baud_rate, padding_ms);
            100
        }
    }

    /// Calculates the standard Modbus RTU CRC16 checksum for a byte buffer.
    pub fn crc16(data: Vec<u8>) -> u16 {
        crate::core::crc::crc16(&data)
    }

    /// Verifies the trailing little-endian CRC16 checksum of a raw RTU frame.
    pub fn check_crc(frame: Vec<u8>) -> bool {
        crate::core::crc::check_crc(&frame)
    }

    /// Packs boolean coil values into bytes (8 coils per byte, LSB-first).
    pub fn pack_coils(values: Vec<bool>) -> Vec<u8> {
        crate::core::pdu::pack_coils(&values)
    }

    /// Unpacks raw bytes into an array of boolean coil states of length `quantity`.
    pub fn unpack_coils(bytes: Vec<u8>, quantity: u16) -> Vec<bool> {
        crate::core::pdu::unpack_coils(&bytes, quantity as usize)
    }
}