// src/nsh_api/scanner.rs

use nsh_core::prelude::*;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

use crate::nsh_api::controller::TransportController;
use crate::nsh_api::types::{to_u8, DiscoveredDevice, ScanProfile, ScanReport, ScanStats};
use crate::runtime::run_on_tokio;
use crate::scanner::{
    calculate_adaptive_timeout, ModbusScanner as CoreModbusScanner, ScanProfile as CoreScanProfile,
    ScanReport as CoreScanReport,
};

fn to_js_scan_report(report: CoreScanReport) -> ScanReport {
    ScanReport {
        devices: report
            .devices
            .into_iter()
            .map(|d| DiscoveredDevice {
                target: d.target,
                slave_id: d.slave_id as u16,
                latency_ms: d.latency.as_millis() as u32,
            })
            .collect(),
        duration_ms: report.duration.as_millis() as u32,
        stats: ScanStats {
            total_probed: report.stats.total_probed as u32,
            discovered_count: report.stats.discovered_count as u32,
            duration_ms: report.stats.duration.as_millis() as u32,
        },
    }
}

/// Device discovery and network scanning utilities for Modbus RTU buses and TCP subnets.
#[module]
pub struct ModbusScanner;

#[module]
impl ModbusScanner {
    /// Calculates the recommended adaptive RTU timeout in milliseconds (`ceil(264000 / baud + paddingMs)`).
    pub fn calculate_adaptive_timeout_ms(baud_rate: u32, padding_ms: u32) -> u32 {
        calculate_adaptive_timeout(baud_rate, padding_ms).as_millis() as u32
    }

    /// Returns the default baud rates list for a scan profile.
    pub fn default_baud_rates(profile: ScanProfile) -> Vec<u32> {
        let p: CoreScanProfile = profile.into();
        p.default_baud_rates()
    }

    /// Returns the recommended padding in milliseconds for a scan profile.
    pub fn default_padding_ms(profile: ScanProfile) -> u32 {
        let p: CoreScanProfile = profile.into();
        p.default_padding_ms()
    }

    /// Scans a range of slave IDs (`startSlaveId..=endSlaveId`) on a registered RTU transport.
    pub async fn scan_rtu(
        controller: Instance<TransportController>,
        transport_id: String,
        start_slave_id: u16,
        end_slave_id: u16,
        timeout_per_device_ms: u32,
    ) -> Result<ScanReport, String> {
        let start = to_u8(start_slave_id, "startSlaveId")?;
        let end = to_u8(end_slave_id, "endSlaveId")?;
        if start > end {
            return Err("startSlaveId must be <= endSlaveId".into());
        }

        let ctrl = controller.with(|c| c.inner.clone());
        let timeout = Duration::from_millis(timeout_per_device_ms as u64);

        run_on_tokio(async move {
            let queue = ctrl.get_queue(&transport_id).await.map_err(|e| e.to_string())?;
            let report = CoreModbusScanner::scan_rtu(&queue, start..=end, timeout).await;
            Ok(to_js_scan_report(report))
        })
        .await
    }

    /// Performs an adaptive RTU scan using a `ScanProfile` and optional progress callback.
    pub async fn scan_rtu_profile(
        controller: Instance<TransportController>,
        transport_id: String,
        start_slave_id: u16,
        end_slave_id: u16,
        baud_rate: u32,
        profile: Option<ScanProfile>,
        #[args(slave_id, probed, total)] on_progress: Option<Callback<(u16, u32, u32)>>,
    ) -> Result<ScanReport, String> {
        let start = to_u8(start_slave_id, "startSlaveId")?;
        let end = to_u8(end_slave_id, "endSlaveId")?;
        if start > end {
            return Err("startSlaveId must be <= endSlaveId".into());
        }

        let ctrl = controller.with(|c| c.inner.clone());
        let prof: CoreScanProfile = profile.unwrap_or_default().into();

        let progress_cb = if let Some(cb) = on_progress {
            let (tx, mut rx) = mpsc::unbounded_channel::<(u16, u32, u32)>();
            spawn(async move {
                while let Some(item) = rx.recv().await {
                    cb.post(item);
                }
            });
            Some(Arc::new(move |slave_id: u8, probed: usize, total: usize| {
                let _ = tx.send((slave_id as u16, probed as u32, total as u32));
            }) as Arc<dyn Fn(u8, usize, usize) + Send + Sync>)
        } else {
            None
        };

        run_on_tokio(async move {
            let queue = ctrl.get_queue(&transport_id).await.map_err(|e| e.to_string())?;
            let report =
                CoreModbusScanner::scan_rtu_profile(&queue, start..=end, baud_rate, prof, progress_cb)
                    .await;
            Ok(to_js_scan_report(report))
        })
        .await
    }

    /// Concurrently scans a list of IP/host strings for Modbus TCP servers.
    pub async fn scan_tcp(
        hosts: Vec<String>,
        port: Option<u16>,
        unit_id: Option<u16>,
        timeout_ms: Option<u32>,
        max_concurrency: Option<u32>,
    ) -> Result<ScanReport, String> {
        #[cfg(all(feature = "tcp", not(target_arch = "wasm32")))]
        {
            let port = port.unwrap_or(502);
            let unit_id = to_u8(unit_id.unwrap_or(1), "unitId")?;
            let timeout = Duration::from_millis(timeout_ms.unwrap_or(500) as u64);
            let concurrency = max_concurrency.unwrap_or(16).max(1) as usize;

            run_on_tokio(async move {
                let report =
                    CoreModbusScanner::scan_tcp(hosts, port, unit_id, timeout, concurrency).await;
                Ok(to_js_scan_report(report))
            })
            .await
        }
        #[cfg(not(all(feature = "tcp", not(target_arch = "wasm32"))))]
        {
            let _ = (hosts, port, unit_id, timeout_ms, max_concurrency);
            Err("TCP scanning is not supported on this target".into())
        }
    }
}