// src/nsh_api/schema.rs

use nsh_core::prelude::*;
use serde_json::{Map, Number, Value as JsonValue};
use std::collections::HashMap;

use crate::core::register_data::WordOrder as CoreWordOrder;
use crate::nsh_api::client::ModbusClient;
use crate::nsh_api::register_data::RegisterData;
use crate::nsh_api::types::{to_u8, FieldType, TableKind, WordOrder};
use crate::runtime::run_on_tokio;
use crate::schema::{
    BoundSchema as CoreBoundSchema, DeviceSchema as CoreDeviceSchema, FieldType as CoreFieldType,
    FieldValue as CoreFieldValue, GroupSubfield, SchemaField, SchemaGroup as CoreSchemaGroup,
    TableKind as CoreTableKind,
};

fn parse_bitmask_map(bits: JsonValue) -> Result<HashMap<String, u8>, String> {
    let obj = bits
        .as_object()
        .ok_or_else(|| "Bitmask definition must be an object mapping flag names to bit indices (0..15)".to_string())?;
    let mut map = HashMap::with_capacity(obj.len());
    for (k, v) in obj {
        let bit = v
            .as_u64()
            .ok_or_else(|| format!("Bit index for flag '{}' must be an integer 0..=15", k))?;
        if bit > 15 {
            return Err(format!("Bit index for flag '{}' out of range: {} (must be 0..=15)", k, bit));
        }
        map.insert(k.clone(), bit as u8);
    }
    Ok(map)
}

fn field_value_to_json(val: CoreFieldValue) -> JsonValue {
    match val {
        CoreFieldValue::Bool(b) => JsonValue::Bool(b),
        CoreFieldValue::U16(v) => JsonValue::Number(Number::from(v)),
        CoreFieldValue::I16(v) => JsonValue::Number(Number::from(v)),
        CoreFieldValue::U32(v) => JsonValue::Number(Number::from(v)),
        CoreFieldValue::I32(v) => JsonValue::Number(Number::from(v)),
        CoreFieldValue::F32(v) => Number::from_f64(v as f64)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        CoreFieldValue::F64(v) => Number::from_f64(v)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        CoreFieldValue::String(s) => JsonValue::String(s),
        CoreFieldValue::Bitmask(m) => {
            let mut obj = Map::new();
            for (k, b) in m {
                obj.insert(k, JsonValue::Bool(b));
            }
            JsonValue::Object(obj)
        }
    }
}

fn json_to_int(v: &JsonValue) -> Option<i64> {
    if let Some(i) = v.as_i64() {
        Some(i)
    } else if let Some(u) = v.as_u64() {
        i64::try_from(u).ok()
    } else if let Some(f) = v.as_f64() {
        if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
            Some(f as i64)
        } else {
            None
        }
    } else {
        None
    }
}

fn json_to_field_value(ft: &CoreFieldType, val: &JsonValue) -> Result<CoreFieldValue, String> {
    match ft {
        CoreFieldType::Bool => val
            .as_bool()
            .map(CoreFieldValue::Bool)
            .ok_or_else(|| "Expected boolean value".into()),
        CoreFieldType::U16 => {
            let n = json_to_int(val).ok_or_else(|| "Expected integer value for U16".to_string())?;
            u16::try_from(n)
                .map(CoreFieldValue::U16)
                .map_err(|_| format!("Value {} out of range for U16 (0..=65535)", n))
        }
        CoreFieldType::I16 => {
            let n = json_to_int(val).ok_or_else(|| "Expected integer value for I16".to_string())?;
            i16::try_from(n)
                .map(CoreFieldValue::I16)
                .map_err(|_| format!("Value {} out of range for I16 (-32768..=32767)", n))
        }
        CoreFieldType::U32 => {
            let n = val
                .as_u64()
                .or_else(|| json_to_int(val).and_then(|i| u64::try_from(i).ok()))
                .ok_or_else(|| "Expected non-negative integer value for U32".to_string())?;
            u32::try_from(n)
                .map(CoreFieldValue::U32)
                .map_err(|_| format!("Value {} out of range for U32", n))
        }
        CoreFieldType::I32 => {
            let n = json_to_int(val).ok_or_else(|| "Expected integer value for I32".to_string())?;
            i32::try_from(n)
                .map(CoreFieldValue::I32)
                .map_err(|_| format!("Value {} out of range for I32", n))
        }
        CoreFieldType::F32 => {
            let f = val
                .as_f64()
                .ok_or_else(|| "Expected number value for F32".to_string())?;
            Ok(CoreFieldValue::F32(f as f32))
        }
        CoreFieldType::F64 => {
            let f = val
                .as_f64()
                .ok_or_else(|| "Expected number value for F64".to_string())?;
            Ok(CoreFieldValue::F64(f))
        }
        CoreFieldType::String(_) => val
            .as_str()
            .map(|s| CoreFieldValue::String(s.to_owned()))
            .ok_or_else(|| "Expected string value".into()),
        CoreFieldType::Bitmask(_) => {
            let obj = val
                .as_object()
                .ok_or_else(|| "Expected object mapping flag names to booleans for Bitmask".to_string())?;
            let mut map = HashMap::with_capacity(obj.len());
            for (k, v) in obj {
                let b = v
                    .as_bool()
                    .ok_or_else(|| format!("Bitmask flag '{}' value must be boolean", k))?;
                map.insert(k.clone(), b);
            }
            Ok(CoreFieldValue::Bitmask(map))
        }
    }
}

/// Contiguous block of registers read and decoded in a single Modbus transaction.
#[class]
#[derive(Clone)]
pub struct SchemaGroup {
    pub(crate) inner: CoreSchemaGroup,
}

impl From<CoreSchemaGroup> for SchemaGroup {
    fn from(inner: CoreSchemaGroup) -> Self {
        Self { inner }
    }
}

#[class]
impl SchemaGroup {
    /// Creates an empty contiguous register group.
    pub fn new(
        name: String,
        address: u16,
        table: Option<TableKind>,
        word_order: Option<WordOrder>,
    ) -> Self {
        let tbl: CoreTableKind = table.unwrap_or_default().into();
        let ord: CoreWordOrder = word_order.unwrap_or_default().into();
        Self {
            inner: CoreSchemaGroup::new(name, address, tbl, ord),
        }
    }

    /// Symbolic name of this group.
    #[getter]
    pub fn name(&self) -> String {
        self.inner.name.clone()
    }

    /// Starting Modbus register address of this group.
    #[getter]
    pub fn address(&self) -> u16 {
        self.inner.address
    }

    /// Target Modbus table (`"holding"` or `"input"`).
    #[getter]
    pub fn table(&self) -> TableKind {
        self.inner.table.into()
    }

    /// Word ordering applied across multi-register subfields.
    #[getter]
    pub fn word_order(&self) -> WordOrder {
        self.inner.word_order.into()
    }

    /// Adds a scalar subfield at `offset` registers from the group base address.
    pub fn add_subfield(
        this: Instance<Self>,
        name: String,
        offset: u16,
        field_type: FieldType,
    ) -> Instance<Self> {
        let ft: CoreFieldType = field_type.into();
        this.with_mut(|g| {
            g.inner.subfields.push(GroupSubfield {
                name,
                offset,
                field_type: ft,
                bit: None,
            });
        });
        this
    }

    /// Adds a boolean subfield targeting bit `bit` (0..=15) at `offset`.
    pub fn add_bit_subfield(
        this: Instance<Self>,
        name: String,
        offset: u16,
        bit: u16,
    ) -> Result<Instance<Self>, String> {
        let b = to_u8(bit, "bit")?;
        if b > 15 {
            return Err(format!("Invalid bit index: {} (must be 0..=15)", b));
        }
        this.with_mut(|g| {
            g.inner.subfields.push(GroupSubfield {
                name,
                offset,
                field_type: CoreFieldType::Bool,
                bit: Some(b),
            });
        });
        Ok(this)
    }

    /// Adds a fixed-length ASCII/UTF-8 string subfield spanning `registerCount` registers.
    pub fn add_string_subfield(
        this: Instance<Self>,
        name: String,
        offset: u16,
        register_count: u32,
    ) -> Instance<Self> {
        this.with_mut(|g| {
            g.inner.subfields.push(GroupSubfield {
                name,
                offset,
                field_type: CoreFieldType::String(register_count as usize),
                bit: None,
            });
        });
        this
    }

    /// Adds a bitmask subfield mapping flag names to bit positions (0..=15).
    pub fn add_bitmask_subfield(
        this: Instance<Self>,
        name: String,
        offset: u16,
        bits: JsonValue,
    ) -> Result<Instance<Self>, String> {
        let map = parse_bitmask_map(bits)?;
        this.with_mut(|g| {
            g.inner.subfields.push(GroupSubfield {
                name,
                offset,
                field_type: CoreFieldType::Bitmask(map),
                bit: None,
            });
        });
        Ok(this)
    }

    /// Total number of consecutive 16-bit registers spanned by this group.
    pub fn total_registers(&self) -> u16 {
        self.inner.total_registers()
    }

    /// Decodes a `RegisterData` buffer into an object of named subfield values.
    pub fn decode_group(&self, data: &RegisterData) -> Result<JsonValue, String> {
        let decoded = self.inner.decode_group(data.inner()).map_err(|e| e.to_string())?;
        let mut obj = Map::with_capacity(decoded.len());
        for (k, v) in decoded {
            obj.insert(k, field_value_to_json(v));
        }
        Ok(JsonValue::Object(obj))
    }
}

/// Complete declarative specification of a device's registers, fields, and groups.
#[class]
#[derive(Clone)]
pub struct DeviceSchema {
    pub(crate) inner: CoreDeviceSchema,
}

impl From<CoreDeviceSchema> for DeviceSchema {
    fn from(inner: CoreDeviceSchema) -> Self {
        Self { inner }
    }
}

#[class]
impl DeviceSchema {
    /// Creates an empty `DeviceSchema` with the specified default word order.
    pub fn new(default_word_order: Option<WordOrder>) -> Self {
        Self {
            inner: CoreDeviceSchema::new(default_word_order.unwrap_or_default().into()),
        }
    }

    /// Adds a named scalar field to the schema.
    pub fn add_field(
        this: Instance<Self>,
        name: String,
        address: u16,
        table: TableKind,
        field_type: FieldType,
    ) -> Instance<Self> {
        let tbl: CoreTableKind = table.into();
        let ft: CoreFieldType = field_type.into();
        this.with_mut(|s| {
            let word_order = s.inner.default_word_order;
            s.inner.fields.insert(
                name.clone(),
                SchemaField {
                    name,
                    address,
                    table: tbl,
                    field_type: ft,
                    word_order,
                    bit: None,
                },
            );
        });
        this
    }

    /// Adds a boolean field targeting a specific bit (0..=15) of a 16-bit register.
    pub fn add_bit_field(
        this: Instance<Self>,
        name: String,
        address: u16,
        table: TableKind,
        bit: u16,
    ) -> Result<Instance<Self>, String> {
        let b = to_u8(bit, "bit")?;
        if b > 15 {
            return Err(format!("Invalid bit index: {} (must be 0..=15)", b));
        }
        let tbl: CoreTableKind = table.into();
        this.with_mut(|s| {
            let word_order = s.inner.default_word_order;
            s.inner.fields.insert(
                name.clone(),
                SchemaField {
                    name,
                    address,
                    table: tbl,
                    field_type: CoreFieldType::Bool,
                    word_order,
                    bit: Some(b),
                },
            );
        });
        Ok(this)
    }

    /// Adds a fixed-length string field spanning `registerCount` consecutive registers.
    pub fn add_string_field(
        this: Instance<Self>,
        name: String,
        address: u16,
        table: TableKind,
        register_count: u32,
    ) -> Instance<Self> {
        let tbl: CoreTableKind = table.into();
        this.with_mut(|s| {
            let word_order = s.inner.default_word_order;
            s.inner.fields.insert(
                name.clone(),
                SchemaField {
                    name,
                    address,
                    table: tbl,
                    field_type: CoreFieldType::String(register_count as usize),
                    word_order,
                    bit: None,
                },
            );
        });
        this
    }

    /// Adds a bitmask field mapping flag names to bit positions (0..=15).
    pub fn add_bitmask_field(
        this: Instance<Self>,
        name: String,
        address: u16,
        table: TableKind,
        bits: JsonValue,
    ) -> Result<Instance<Self>, String> {
        let map = parse_bitmask_map(bits)?;
        let tbl: CoreTableKind = table.into();
        this.with_mut(|s| {
            let word_order = s.inner.default_word_order;
            s.inner.fields.insert(
                name.clone(),
                SchemaField {
                    name,
                    address,
                    table: tbl,
                    field_type: CoreFieldType::Bitmask(map),
                    word_order,
                    bit: None,
                },
            );
        });
        Ok(this)
    }

    /// Default word ordering applied to schema fields.
    #[getter]
    pub fn default_word_order(&self) -> WordOrder {
        self.inner.default_word_order.into()
    }

    /// Adds a contiguous `SchemaGroup` to this device schema.
    pub fn add_group(this: Instance<Self>, group: &SchemaGroup) -> Instance<Self> {
        let g = group.inner.clone();
        this.with_mut(|s| {
            s.inner.groups.insert(g.name.clone(), g);
        });
        this
    }

    /// Returns `true` if a standalone field with `name` exists.
    pub fn has_field(&self, name: String) -> bool {
        self.inner.fields.contains_key(&name)
    }

    /// Returns `true` if a group with `name` exists.
    pub fn has_group(&self, name: String) -> bool {
        self.inner.groups.contains_key(&name)
    }

    /// Lists all standalone field names in this schema.
    pub fn field_names(&self) -> Vec<String> {
        self.inner.fields.keys().cloned().collect()
    }

    /// Lists all group names in this schema.
    pub fn group_names(&self) -> Vec<String> {
        self.inner.groups.keys().cloned().collect()
    }
}

/// Active binding between a `DeviceSchema` and a `ModbusClient` for named reads/writes.
#[class]
#[derive(Clone)]
pub struct BoundSchema {
    inner: CoreBoundSchema,
}

#[class]
impl BoundSchema {
    /// Binds a `DeviceSchema` to a `ModbusClient`.
    pub fn new(client: &ModbusClient, schema: &DeviceSchema) -> Self {
        Self {
            inner: CoreBoundSchema::new(client.inner.clone(), schema.inner.clone()),
        }
    }

    /// Underlying `ModbusClient`.
    #[getter]
    pub fn client(&self) -> ModbusClient {
        ModbusClient::from(self.inner.client().clone())
    }

    /// Underlying `DeviceSchema`.
    #[getter]
    pub fn schema(&self) -> DeviceSchema {
        DeviceSchema::from(self.inner.schema().clone())
    }

    /// Reads and decodes a single field (or `"group.subfield"` path) from the device.
    pub async fn read_field(this: Instance<Self>, name: String) -> Result<JsonValue, String> {
        let bound = this.with(|b| b.inner.clone());
        run_on_tokio(async move {
            let val = bound.read_field(&name).await.map_err(|e| e.to_string())?;
            Ok(field_value_to_json(val))
        })
        .await
    }

    /// Reads and decodes an entire contiguous group in a single Modbus transaction.
    pub async fn read_group(this: Instance<Self>, name: String) -> Result<JsonValue, String> {
        let bound = this.with(|b| b.inner.clone());
        run_on_tokio(async move {
            let map = bound.read_group(&name).await.map_err(|e| e.to_string())?;
            let mut obj = Map::with_capacity(map.len());
            for (k, v) in map {
                obj.insert(k, field_value_to_json(v));
            }
            Ok(JsonValue::Object(obj))
        })
        .await
    }

    /// Encodes and writes a value to a named field (or `"group.subfield"` path).
    pub async fn write_field(
        this: Instance<Self>,
        name: String,
        value: JsonValue,
    ) -> Result<(), String> {
        let bound = this.with(|b| b.inner.clone());
        let field_type = if let Some((group_name, subfield_name)) = name.split_once('.') {
            let group = bound
                .schema()
                .groups
                .get(group_name)
                .ok_or_else(|| format!("Group '{}' not found in schema", group_name))?;
            group
                .subfields
                .iter()
                .find(|sf| sf.name == subfield_name)
                .map(|sf| sf.field_type.clone())
                .ok_or_else(|| {
                    format!(
                        "Subfield '{}' not found in group '{}'",
                        subfield_name, group_name
                    )
                })?
        } else {
            bound
                .schema()
                .fields
                .get(&name)
                .map(|f| f.field_type.clone())
                .ok_or_else(|| format!("Field '{}' not found in schema", name))?
        };

        let typed_val = json_to_field_value(&field_type, &value)?;
        run_on_tokio(async move {
            bound
                .write_field(&name, typed_val)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Encodes and writes multiple subfields of a contiguous holding-register group.
    pub async fn write_group(
        this: Instance<Self>,
        name: String,
        values: JsonValue,
    ) -> Result<(), String> {
        let obj = values
            .as_object()
            .ok_or_else(|| "writeGroup expects a plain object mapping subfield names to values".to_string())?;

        let bound = this.with(|b| b.inner.clone());
        let group = bound
            .schema()
            .groups
            .get(&name)
            .ok_or_else(|| format!("Group '{}' not found in schema", name))?
            .clone();

        let mut typed_map = HashMap::with_capacity(obj.len());
        for (k, v) in obj {
            let sf = group
                .subfields
                .iter()
                .find(|sf| &sf.name == k)
                .ok_or_else(|| format!("Subfield '{}' not found in group '{}'", k, name))?;
            typed_map.insert(k.clone(), json_to_field_value(&sf.field_type, v)?);
        }

        run_on_tokio(async move {
            bound
                .write_group(&name, &typed_map)
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }
}