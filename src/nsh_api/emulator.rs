// src/nsh_api/emulator.rs

use nsh_core::prelude::*;
use std::time::Duration;

use crate::core::framing::FramingKind as CoreFramingKind;
use crate::error::ExceptionCode as CoreExceptionCode;
use crate::nsh_api::types::{
    to_u8, EmulatorRegisterType, ExceptionCode, FramingKind, InfinityChangeParams,
};
use crate::runtime::run_on_tokio;
use crate::transport::emulator::{
    InfinityChangeParams as CoreInfinityChangeParams, SlaveEmulator as CoreSlaveEmulator,
};

/// In-memory Modbus RTU/TCP slave emulator for testing and offline simulation.
#[class]
#[derive(Clone)]
pub struct SlaveEmulator {
    pub(crate) inner: CoreSlaveEmulator,
    pub(crate) slave_id: u8,
    pub(crate) framing: CoreFramingKind,
}

#[class]
impl SlaveEmulator {
    /// Creates a new in-memory Modbus slave emulator.
    pub fn new(slave_id: u16, framing: Option<FramingKind>) -> Result<Self, String> {
        let slave_id = to_u8(slave_id, "slaveId")?;
        let framing_kind: CoreFramingKind = framing.unwrap_or_default().into();
        Ok(Self {
            inner: CoreSlaveEmulator::new(slave_id, framing_kind),
            slave_id,
            framing: framing_kind,
        })
    }

    /// Emulated slave/unit ID.
    #[getter]
    pub fn slave_id(&self) -> u16 {
        self.slave_id as u16
    }

    /// Framing mode (`"rtu"` or `"tcp"`).
    #[getter]
    pub fn framing(&self) -> FramingKind {
        self.framing.into()
    }

    /// Sets an artificial response delay in milliseconds.
    pub async fn set_response_latency_ms(this: Instance<Self>, latency_ms: u32) {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.set_response_latency(Duration::from_millis(latency_ms as u64))
                .await;
        })
        .await
    }

    /// Returns the currently configured response latency in milliseconds.
    pub async fn get_response_latency_ms(this: Instance<Self>) -> u32 {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move { emu.response_latency().await.as_millis() as u32 }).await
    }

    /// Configures a simulated Modbus exception for a given function code and address.
    pub async fn set_exception(
        this: Instance<Self>,
        function_code: u16,
        address: u16,
        exception: ExceptionCode,
    ) -> Result<(), String> {
        let fc = to_u8(function_code, "functionCode")?;
        let emu = this.with(|s| s.inner.clone());
        let exc: CoreExceptionCode = exception.into();
        run_on_tokio(async move {
            emu.set_exception(fc, address, exc).await;
        })
        .await;
        Ok(())
    }

    /// Configures a simulated raw numeric Modbus exception code for a given function code and address.
    pub async fn set_raw_exception(
        this: Instance<Self>,
        function_code: u16,
        address: u16,
        exception_code: u16,
    ) -> Result<(), String> {
        let fc = to_u8(function_code, "functionCode")?;
        let code = to_u8(exception_code, "exceptionCode")?;
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.set_exception(fc, address, CoreExceptionCode::from(code))
                .await;
        })
        .await;
        Ok(())
    }

    /// Clears a previously configured simulated exception.
    pub async fn clear_exception(
        this: Instance<Self>,
        function_code: u16,
        address: u16,
    ) -> Result<(), String> {
        let fc = to_u8(function_code, "functionCode")?;
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.clear_exception(fc, address).await;
        })
        .await;
        Ok(())
    }

    /// Clears all registers, coils, active simulations, and exceptions.
    pub async fn clear_all(this: Instance<Self>) {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.clear_all().await;
        })
        .await
    }

    /// Starts a periodic background simulation fluctuating register/coil values.
    pub async fn infinity_change(this: Instance<Self>, params: InfinityChangeParams) {
        let emu = this.with(|s| s.inner.clone());
        let sim_params = CoreInfinityChangeParams::new(
            params.register_type.into(),
            params.address,
            (params.min, params.max),
            Duration::from_millis(params.interval_ms as u64),
        )
        .step(params.step.unwrap_or(1));

        run_on_tokio(async move {
            emu.infinity_change(sim_params).await;
        })
        .await
    }

    /// Stops an active `infinityChange` simulation on the specified register.
    pub async fn stop_infinity_change(
        this: Instance<Self>,
        register_type: EmulatorRegisterType,
        address: u16,
    ) {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.stop_infinity_change(register_type.into(), address).await;
        })
        .await
    }

    /// Stops all active `infinityChange` simulations.
    pub async fn stop_all_infinity_change(this: Instance<Self>) {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.stop_all_infinity_change().await;
        })
        .await
    }

    /// Sets the value of a 16-bit holding register.
    pub async fn set_holding_register(this: Instance<Self>, address: u16, value: u16) {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.set_holding_register(address, value).await;
        })
        .await
    }

    /// Reads the current in-memory value of a holding register, or `null` if unset.
    pub async fn get_holding_register(this: Instance<Self>, address: u16) -> Option<u16> {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move { emu.get_holding_register(address).await }).await
    }

    /// Sets the value of a 16-bit input register.
    pub async fn set_input_register(this: Instance<Self>, address: u16, value: u16) {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.set_input_register(address, value).await;
        })
        .await
    }

    /// Sets the boolean state of a coil.
    pub async fn set_coil(this: Instance<Self>, address: u16, value: bool) {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.set_coil(address, value).await;
        })
        .await
    }

    /// Sets the boolean state of a discrete input.
    pub async fn set_discrete_input(this: Instance<Self>, address: u16, value: bool) {
        let emu = this.with(|s| s.inner.clone());
        run_on_tokio(async move {
            emu.set_discrete_input(address, value).await;
        })
        .await
    }
}