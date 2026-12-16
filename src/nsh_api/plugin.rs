// src/nsh_api/plugin.rs

use nsh_core::prelude::*;

/// Plugin container for registering custom / proprietary Modbus function codes from TSX.
#[class]
#[derive(Clone)]
pub struct ModbusPlugin {
    name: String,
    pub(crate) fn_names: Vec<String>,
    pub(crate) build_callbacks: Vec<Callback<Vec<u8>, Vec<u8>>>,
    pub(crate) parse_callbacks: Vec<Callback<Vec<u8>, Vec<u8>>>,
}

#[class]
impl ModbusPlugin {
    /// Creates a new `ModbusPlugin` with the given plugin name.
    pub fn new(name: String) -> Self {
        Self {
            name,
            fn_names: Vec::new(),
            build_callbacks: Vec::new(),
            parse_callbacks: Vec::new(),
        }
    }

    /// Name of this plugin.
    #[getter]
    pub fn name(&self) -> String {
        self.name.clone()
    }

    /// Registers a custom Modbus function handler (`buildRequest` and `parseResponse` over raw PDU bytes).
    pub fn add_function(
        this: Instance<Self>,
        name: String,
        #[args(args)] build_request: Callback<Vec<u8>, Vec<u8>>,
        #[args(response_pdu)] parse_response: Callback<Vec<u8>, Vec<u8>>,
    ) -> Instance<Self> {
        this.with_mut(|p| {
            if let Some(pos) = p.fn_names.iter().position(|n| n == &name) {
                p.build_callbacks[pos] = build_request;
                p.parse_callbacks[pos] = parse_response;
            } else {
                p.fn_names.push(name);
                p.build_callbacks.push(build_request);
                p.parse_callbacks.push(parse_response);
            }
        });
        this
    }

    /// Lists all custom function names registered in this plugin.
    pub fn function_names(&self) -> Vec<String> {
        self.fn_names.clone()
    }
}