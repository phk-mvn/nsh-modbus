# nsh-modbus

Modbus RTU & TCP native module (`nshm`) for **[nsh (native-shell)](https://nsh.dev)** — use full-featured Modbus communication, polling, declarative device schemas, network scanning, traffic sniffing, and slave emulation directly from **pure TSX/TypeScript** without writing any Rust.

> **Note:** This library is distributed via GitHub / the `nsh` Directory and is not published to `crates.io`.

---

## Features

- **Modbus RTU & TCP**: Serial RTU (RS-485 / RS-232) and TCP/IP (MBAP) transports with priority-serialized port queues (`immediate`, `normal`, `polling`) to prevent bus collisions.
- **High-Level Client (`ModbusClient`)**: Standard function codes (FC 01–06, 15, 16), raw PDU exchange, automatic retries, and configurable timeouts.
- **Typed Register Decoding (`RegisterData`)**: Read/write `u16`, `i16`, `u32`, `i32`, `f32`, `f64`, and ASCII/UTF-8 strings with configurable `WordOrder`.
- **Background Polling (`PollingManager` & `PollingTask`)**: Multi-action periodic polling with linear/exponential backoff, pause/resume, dynamic intervals, and event streams.
- **Declarative Schemas (`DeviceSchema`, `SchemaGroup`, `BoundSchema`)**: Map registers, bitfields, bitmasks, and strings to named fields and contiguous register groups.
- **Device Discovery (`ModbusScanner`)**: Adaptive RTU bus scanning with profiles (`quick`, `deep`, `custom`) and concurrent TCP subnet scanning.
- **In-Memory Simulation (`SlaveEmulator`)**: Offline RTU/TCP slave emulator with simulated latency, protocol exceptions, and automated value fluctuation (`infinityChange`).
- **Diagnostics & Extensibility**: Live `TrafficSniffer`, debounced `PortConnectionTracker` & `DeviceConnectionTracker`, and `ModbusPlugin` for custom/proprietary function codes.

---

## Quick Start (Pure TSX)

### 1. Managed Session with `TransportController` (TCP & RTU)

```tsx
import { TransportController } from "nsh-modbus";

const controller = new TransportController();

// Connect to a Modbus TCP device
const tcpId = await controller.addTcp("127.0.0.1:502");

// Or connect to a Modbus RTU serial device (8N1)
const rtuId = await controller.addRtu("/dev/ttyUSB0", 9600);
// Or with custom serial settings (e.g. 8E1):
// await controller.addRtuWithConfig("plc-bus", "/dev/ttyUSB0", 19200, 8, 1, "even");

// Create clients targeting slave/unit IDs
const tcpClient = await controller.createClient(tcpId, 1, {
  timeoutMs: 1000,
  retryCount: 2,
  retryDelayMs: 100,
});
const rtuClient = await controller.createClient(rtuId, 5);

// Read 4 holding registers starting at address 0
const regs = await tcpClient.readHoldingRegisters(0, 4);
console.log("Raw:", regs.asArray());
console.log("U16[0]:", regs.getU16(0));
console.log("F32[1..3]:", regs.getF32(1, "bigEndian"));

// Write a single holding register on the RTU slave
await rtuClient.writeSingleRegister(0, 42);

// Clean up when done
await controller.removeTransport(tcpId);
await controller.removeTransport(rtuId);
```

### 2. Direct Client (Standalone)

```tsx
import { ModbusClient } from "nsh-modbus";

// Direct Modbus TCP connection
const tcpClient = await ModbusClient.tcp("192.168.1.50:502", 1);
const coils = await tcpClient.readCoils(0, 8);
console.log("TCP Coils:", coils);

// Direct Modbus RTU connection
const rtuClient = await ModbusClient.rtu("/dev/ttyUSB0", 9600, 1);
const regs = await rtuClient.readHoldingRegisters(0, 4);
console.log("RTU Registers:", regs.asArray());
```

### 3. Periodic Polling

```tsx
import { TransportController, PollingTask } from "nsh-modbus";

const controller = new TransportController();
const port = await controller.addRtu("/dev/ttyUSB0", 57600);
const client = await controller.createClient(port, 5);

const task = PollingTask.readHoldingRegisters("sensors", 1000, client, 0, 10)
  .retryMode("exponential")
  .maxRetries(3)
  .onData((data) => {
    console.log("Temperature:", data.getF32(0));
  })
  .onError((err) => {
    console.error("Poll error:", err);
  });

await controller.addPollingTask(port, task);
```

### 4. Declarative Device Schema

```tsx
import { ModbusClient, DeviceSchema, SchemaGroup, BoundSchema } from "nsh-modbus";

const telemetry = new SchemaGroup("telemetry", 0, "holding", "bigEndian")
  .addSubfield("voltage", 0, "f32")
  .addSubfield("current", 2, "f32")
  .addBitSubfield("alarm", 4, 0);

const schema = new DeviceSchema("bigEndian")
  .addGroup(telemetry)
  .addField("setpoint", 100, "holding", "u16");

const client = await ModbusClient.tcp("127.0.0.1:502", 1);
const device = new BoundSchema(client, schema);

const values = await device.readGroup("telemetry");
console.log(values); // { voltage: ..., current: ..., alarm: ... }

await device.writeField("setpoint", 250);
```

---

## Documentation

Detailed API reference for every exported class, module, and type:

- **[Transports, Client & Register Data](./docs/transports-and-client.md)**
  - `TransportController`, `ModbusClient`, `PortQueueHandle`, `RegisterData`, `ModbusUtils`
  - Connection options, word orders, serial parity, RS modes, and priority levels
- **[Polling & Declarative Schemas](./docs/polling-and-schemas.md)**
  - `PollingManager`, `PollingTask`, `PollingEvent`, `RetryMode`
  - `DeviceSchema`, `SchemaGroup`, `BoundSchema`, `TableKind`, `FieldType`
- **[Scanner, Emulator, Diagnostics & Plugins](./docs/scanner-emulator-and-diagnostics.md)**
  - `ModbusScanner` (`scanRtu`, `scanRtuProfile`, `scanTcp`)
  - `SlaveEmulator` (in-memory simulation, exceptions, `infinityChange`)
  - `TrafficSniffer`, `Subscription`, `DeviceConnectionTracker`, `PortConnectionTracker`
  - `ModbusPlugin` (custom/proprietary Modbus function codes)

---

## License

MIT
