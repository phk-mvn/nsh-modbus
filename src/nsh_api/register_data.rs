// src/nsh_api/register_data.rs

use nsh_core::prelude::*;

use crate::core::register_data::{RegisterData as CoreRegisterData, WordOrder as CoreWordOrder};
use crate::nsh_api::types::WordOrder;

/// Container for 16-bit Modbus registers with scalar and string decoders.
#[class]
#[derive(Clone)]
pub struct RegisterData {
    inner: CoreRegisterData,
}

impl From<CoreRegisterData> for RegisterData {
    fn from(inner: CoreRegisterData) -> Self {
        Self { inner }
    }
}

#[class]
impl RegisterData {
    /// Creates a `RegisterData` container from an array of 16-bit unsigned register values.
    pub fn new(registers: Vec<u16>) -> Self {
        Self {
            inner: CoreRegisterData::new(registers),
        }
    }

    /// Number of 16-bit registers in the buffer.
    #[getter]
    pub fn length(&self) -> u32 {
        self.inner.len() as u32
    }

    /// Returns `true` if the register buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Returns all raw 16-bit registers as a number array.
    pub fn as_array(&self) -> Vec<u16> {
        self.inner.as_slice().to_vec()
    }

    /// Reads an unsigned 16-bit integer (`u16`) at `index`.
    pub fn get_u16(&self, index: u32) -> Result<u16, String> {
        self.inner.get_u16(index as usize).map_err(|e| e.to_string())
    }

    /// Reads a signed 16-bit integer (`i16`) at `index`.
    pub fn get_i16(&self, index: u32) -> Result<i16, String> {
        self.inner.get_i16(index as usize).map_err(|e| e.to_string())
    }

    /// Reads an unsigned 32-bit integer (`u32`) starting at `index`.
    pub fn get_u32(&self, index: u32, order: Option<WordOrder>) -> Result<u32, String> {
        let ord: CoreWordOrder = order.unwrap_or_default().into();
        self.inner.get_u32(index as usize, ord).map_err(|e| e.to_string())
    }

    /// Reads a signed 32-bit integer (`i32`) starting at `index`.
    pub fn get_i32(&self, index: u32, order: Option<WordOrder>) -> Result<i32, String> {
        let ord: CoreWordOrder = order.unwrap_or_default().into();
        self.inner.get_i32(index as usize, ord).map_err(|e| e.to_string())
    }

    /// Reads a 32-bit IEEE 754 float (`f32`) starting at `index`.
    pub fn get_f32(&self, index: u32, order: Option<WordOrder>) -> Result<f32, String> {
        let ord: CoreWordOrder = order.unwrap_or_default().into();
        self.inner.get_f32(index as usize, ord).map_err(|e| e.to_string())
    }

    /// Reads a 64-bit IEEE 754 double (`f64`) starting at `index`.
    pub fn get_f64(&self, index: u32, order: Option<WordOrder>) -> Result<f64, String> {
        let ord: CoreWordOrder = order.unwrap_or_default().into();
        self.inner.get_f64(index as usize, ord).map_err(|e| e.to_string())
    }

    /// Decodes an ASCII/UTF-8 string spanning `registerCount` words starting at `index`.
    pub fn get_string(&self, index: u32, register_count: u32) -> Result<String, String> {
        self.inner
            .get_string(index as usize, register_count as usize)
            .map_err(|e| e.to_string())
    }

    /// Returns the `u16` register at `index`, or `0` if out of bounds.
    pub fn u16_at(&self, index: u32) -> u16 {
        self.inner.u16(index as usize)
    }

    /// Returns the `i16` register at `index`, or `0` if out of bounds.
    pub fn i16_at(&self, index: u32) -> i16 {
        self.inner.i16(index as usize)
    }

    /// Encodes a `u32` value into two 16-bit registers.
    pub fn u32_to_registers(val: u32, order: Option<WordOrder>) -> Vec<u16> {
        CoreRegisterData::u32_to_registers(val, order.unwrap_or_default().into()).to_vec()
    }

    /// Encodes an `i32` value into two 16-bit registers.
    pub fn i32_to_registers(val: i32, order: Option<WordOrder>) -> Vec<u16> {
        CoreRegisterData::i32_to_registers(val, order.unwrap_or_default().into()).to_vec()
    }

    /// Encodes an `f32` value into two 16-bit registers.
    pub fn f32_to_registers(val: f32, order: Option<WordOrder>) -> Vec<u16> {
        CoreRegisterData::f32_to_registers(val, order.unwrap_or_default().into()).to_vec()
    }

    /// Encodes an `f64` value into four 16-bit registers.
    pub fn f64_to_registers(val: f64, order: Option<WordOrder>) -> Vec<u16> {
        CoreRegisterData::f64_to_registers(val, order.unwrap_or_default().into()).to_vec()
    }

    /// Encodes a string into 16-bit registers (2 ASCII bytes per register).
    pub fn string_to_registers(s: String) -> Vec<u16> {
        CoreRegisterData::string_to_registers(&s)
    }

    /// Returns the first register as `u16`, or `0` if empty.
    pub fn as_u16(&self) -> u16 {
        self.inner.as_u16()
    }

    /// Returns the first register as `i16`, or `0` if empty.
    pub fn as_i16(&self) -> i16 {
        self.inner.as_i16()
    }

    /// Reads registers 0..2 as big-endian `u32`, or `0` on error.
    pub fn as_u32_be(&self) -> u32 {
        self.inner.as_u32_be()
    }

    /// Reads registers 0..2 as little-endian `u32`, or `0` on error.
    pub fn as_u32_le(&self) -> u32 {
        self.inner.as_u32_le()
    }

    /// Reads registers 0..2 as big-endian `i32`, or `0` on error.
    pub fn as_i32_be(&self) -> i32 {
        self.inner.as_i32_be()
    }

    /// Reads registers 0..2 as little-endian `i32`, or `0` on error.
    pub fn as_i32_le(&self) -> i32 {
        self.inner.as_i32_le()
    }

    /// Reads registers 0..2 as big-endian `f32`, or `0.0` on error.
    pub fn as_f32_be(&self) -> f32 {
        self.inner.as_f32_be()
    }

    /// Reads registers 0..2 as little-endian `f32`, or `0.0` on error.
    pub fn as_f32_le(&self) -> f32 {
        self.inner.as_f32_le()
    }
}

impl RegisterData {
    #[cfg(feature = "schema")]
    pub(crate) fn inner(&self) -> &CoreRegisterData {
        &self.inner
    }
}