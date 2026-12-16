# Transports, Client & Register Data

This guide covers session management, direct and managed Modbus clients, raw port queues, register decoding/encoding, and utility helpers.

---

## Types & Enums

### `WordOrder`
Word and byte order for multi-register values (`u32`, `i32`, `f32`, `f64`).
- `"bigEndian"` *(default)* — AB CD (standard Modbus convention)
- `"littleEndian"` — CD AB
- `"bigEndianByteSwap"` — BA DC
- `"littleEndianByteSwap"` — DC BA

### `RsMode`
Physical bus standard or network mode.
- `"rs485"` *(default)* — RS-485 multidrop bus (multiple slaves, RTU framing)
- `"rs232"` — RS-232 point-to-point serial line (max 1 slave, RTU framing)
- `"tcp"` — Modbus TCP/IP connection (MBAP framing)

### `SerialParity`
Serial parity mode for RTU configuration.
- `"none"` *(default)*
- `"odd"`
- `"even"`

### `FramingKind`
Protocol framing mode.
- `"rtu"` *(default)* — Slave ID + PDU + CRC16
- `"tcp"` — 7-byte MBAP header + PDU

### `Priority`
Queue execution priority for Modbus requests.
- `"immediate"` — Urgent writes
- `"normal"` *(default)* — Standard reads/writes
- `"polling"` — Background polling

### `ClientOptions`
```ts
interface ClientOptions {
  timeoutMs?: number;       // Timeout per attempt in ms (default: 1000)
  retryCount?: number;      // Retries after failure (default: 2)
  retryDelayMs?: number;    // Delay between retries in ms (default: 100)
  totalTimeoutMs?: number;  // Cumulative timeout across retries in ms (default: 5000, 0 disables)
}
```

### `CreateClientOptions`
```ts
interface CreateClientOptions {
  slaveId: number;                    // Target Modbus slave address (1..=247)
  transportId?: string;               // Explicit transport ID; if omitted, auto-routes by rsMode
  clientId?: string;                  // Unique client ID (auto-generated if omitted)
  rsMode?: RsMode;                    // Physical mode for auto-routing
  allowDuplicateSlaveId?: boolean;    // Allow duplicate slave ID on the same port (default: false)
  clientOptions?: ClientOptions;      // Request timeout and retry options
}
```

### `TransportStatus`
```ts
interface TransportStatus {
  id: string;
  rsMode: RsMode;
  isConnected: boolean;
  slaveIds: number[];
  clientsCount: number;
  lastError?: ConnectionErrorInfo;
}
```

### `RegisteredClient`
```ts
interface RegisteredClient {
  clientId: string;
  slaveId: number;
  transportId: string;
}
```

---

## `TransportController`

Central orchestrator managing active RTU/TCP/Emulator sessions, port queues, clients, and per-transport polling managers.

### Constructors
- `new TransportController()` — Creates a new controller.
- `TransportController.withSniffer(snifferCapacity: number): TransportController` — Creates a controller with a global `TrafficSniffer`.

### Transport Management
- `addRtu(path: string, baudRate: number): Promise<string>` — Opens a serial RTU port (8N1) and returns the transport ID (`path`).
- `addRtuWithConfig(id: string, path: string, baudRate: number, dataBits?: number, stopBits?: number, parity?: SerialParity): Promise<void>` — Opens a serial RTU port with custom ID and line settings (`dataBits`: 5–8, `stopBits`: 1 or 2).
- `addTcp(addr: string): Promise<string>` — Connects to a Modbus TCP server (e.g. `"127.0.0.1:502"`) and returns the transport ID (`addr`).
- `addTcpWithId(id: string, addr: string): Promise<void>` — Connects to a Modbus TCP server with an explicit session ID.
- `addEmulator(id: string, emulator: SlaveEmulator, queueCapacity?: number): Promise<void>` — Registers a `SlaveEmulator` as a transport session.
- `addEmulatorWithSniffer(id: string, emulator: SlaveEmulator, queueCapacity?: number, sniffer?: TrafficSniffer): Promise<void>` — Registers a `SlaveEmulator` with a dedicated `TrafficSniffer`.
- `setRsMode(transportId: string, mode: RsMode): Promise<void>` — Sets the physical RS mode on a transport session.
- `getStatus(transportId: string): Promise<TransportStatus>` — Returns a diagnostic status snapshot.
- `getActiveTransportCount(): Promise<number>` — Returns the number of active/connected transports.
- `listTransports(): Promise<string[]>` — Lists all registered transport session IDs.
- `pauseTransport(id: string): Promise<void>` — Pauses request queue processing on the transport.
- `resumeTransport(id: string): Promise<void>` — Resumes request queue processing on the transport.
- `removeTransport(id: string): Promise<void>` — Closes and removes a registered transport session.
- `getQueue(id: string): Promise<PortQueueHandle>` — Retrieves the `PortQueueHandle` for a transport.
- `writeToPort(transportId: string, rawFrame: number[], timeoutMs: number): Promise<number[]>` — Directly transmits raw bytes with `"immediate"` priority.
- `sniffer(): Promise<TrafficSniffer>` — Returns the global `TrafficSniffer` (requires `TransportController.withSniffer`).

### Client Registry
- `createClient(transportId: string, slaveId: number, options?: ClientOptions): Promise<ModbusClient>` — Creates a `ModbusClient` bound to `transportId` and `slaveId`.
- `createManagedClient(options: CreateClientOptions): Promise<ModbusClient>` — Creates a managed client with RS-mode checks, client IDs, and auto-routing.
- `getClient(clientId: string): Promise<ModbusClient>` — Retrieves a managed client by `clientId`.
- `listClients(transportId?: string): Promise<RegisteredClient[]>` — Lists registered clients, optionally filtered by `transportId`.
- `removeClient(clientId: string): Promise<void>` — Removes a client by `clientId`.
- `reassignClient(clientId: string, newSlaveId: number, allowDuplicate?: boolean): Promise<void>` — Reassigns an existing client to a new slave ID.

### Polling Shortcuts on `TransportController`
For full `PollingManager` / `PollingTask` details, see [Polling & Declarative Schemas](./polling-and-schemas.md).
- `getPollingManager(transportId: string): Promise<PollingManager>`
- `addPollingTask(transportId: string, task: PollingTask): Promise<void>`
- `pollHoldingRegisters(transportId: string, client: ModbusClient, taskId: string, address: number, quantity: number, intervalMs: number): Promise<void>`
- `pollInputRegisters(transportId: string, client: ModbusClient, taskId: string, address: number, quantity: number, intervalMs: number): Promise<void>`
- `subscribePolling(transportId: string, onEvent: (event: PollingEvent) => void): Promise<Subscription>`
- `pausePolling(transportId: string, taskId: string): Promise<void>`
- `resumePolling(transportId: string, taskId: string): Promise<void>`
- `restartPolling(transportId: string, taskId: string): Promise<void>`
- `setPollingIntervalMs(transportId: string, taskId: string, intervalMs: number): Promise<void>`
- `isPollingRunning(transportId: string, taskId: string): Promise<boolean>`
- `isPollingPaused(transportId: string, taskId: string): Promise<boolean>`
- `hasPollingTask(transportId: string, taskId: string): Promise<boolean>`
- `getPollingTaskIds(transportId: string): Promise<string[]>`
- `pauseAllPolling(transportId: string): Promise<void>`
- `resumeAllPolling(transportId: string): Promise<void>`
- `stopAllPolling(transportId: string): Promise<void>`
- `clearAllPolling(transportId: string): Promise<void>`
- `removePollingTask(transportId: string, taskId: string): Promise<void>`

---

## `ModbusClient`

High-level asynchronous Modbus client targeting a specific slave/unit ID.

### Static Constructors
- `ModbusClient.rtu(path: string, baudRate: number, slaveId: number, options?: ClientOptions): Promise<ModbusClient>`
- `ModbusClient.tcp(addr: string, slaveId: number, options?: ClientOptions): Promise<ModbusClient>`
- `ModbusClient.fromEmulator(emulator: SlaveEmulator, options?: ClientOptions): Promise<ModbusClient>`
- `ModbusClient.rtuWithSniffer(path: string, baudRate: number, slaveId: number, sniffer?: TrafficSniffer, options?: ClientOptions): Promise<ModbusClient>`
- `ModbusClient.tcpWithSniffer(addr: string, slaveId: number, sniffer?: TrafficSniffer, options?: ClientOptions): Promise<ModbusClient>`
- `ModbusClient.fromEmulatorWithSniffer(emulator: SlaveEmulator, sniffer?: TrafficSniffer, options?: ClientOptions): Promise<ModbusClient>`
- `ModbusClient.fromQueue(slaveId: number, framing: FramingKind, queue: PortQueueHandle, options?: ClientOptions): ModbusClient`

### Properties & Configuration
- `slaveId: number` *(getter)* — Target Modbus slave/unit ID (`1..=247`).
- `deviceTracker: DeviceConnectionTracker` *(getter)* — Client's internal `DeviceConnectionTracker`.
- `setSlaveId(newSlaveId: number): void` — Updates the slave address for subsequent requests.
- `setDeviceStateHandler(handler: (slaveId: number, isConnected: boolean, error?: ConnectionErrorInfo) => void): Promise<Subscription>` — Attaches a device connection state callback.

### Standard Modbus Operations
- `readCoils(address: number, quantity: number): Promise<boolean[]>` — FC 01.
- `readDiscreteInputs(address: number, quantity: number): Promise<boolean[]>` — FC 02.
- `readHoldingRegisters(address: number, quantity: number): Promise<RegisterData>` — FC 03.
- `readInputRegisters(address: number, quantity: number): Promise<RegisterData>` — FC 04.
- `writeSingleCoil(address: number, value: boolean): Promise<boolean>` — FC 05. Returns echoed state.
- `writeSingleRegister(address: number, value: number): Promise<number>` — FC 06. Returns echoed value.
- `writeMultipleCoils(address: number, values: boolean[]): Promise<number>` — FC 15 (`0x0F`). Returns written coil count.
- `writeMultipleRegisters(address: number, values: number[]): Promise<number>` — FC 16 (`0x10`). Returns written register count.

### Raw Exchange & Plugins
- `rawExchange(pdu: number[], priority?: Priority): Promise<number[]>` — Sends a raw Modbus PDU and returns the response PDU bytes.
- `rawExchangeOpt(pdu: number[], priority?: Priority, ignoreNoResponse?: boolean): Promise<number[]>` — Sends a raw PDU with optional fire-and-forget mode.
- `usePlugin(plugin: ModbusPlugin): void` — Registers custom function handlers from a `ModbusPlugin`.
- `executeCustomFunction(functionName: string, args: number[]): Promise<number[]>` — Executes a registered custom function.

---

## `PortQueueHandle`

Thread-safe handle to a priority-serialized background port queue actor.

- `PortQueueHandle.fromEmulator(emulator: SlaveEmulator, queueCapacity?: number, sniffer?: TrafficSniffer): Promise<PortQueueHandle>`
- `sendFrame(frame: number[], priority: Priority | undefined, timeoutMs: number): Promise<number[]>`
- `sendFrameOpt(frame: number[], priority: Priority | undefined, timeoutMs: number, ignoreNoResponse?: boolean): Promise<number[]>`
- `pause(): Promise<void>` — Pauses queue processing (new requests fail with `ScanActive`).
- `resume(): Promise<void>` — Resumes queue processing.
- `close(): Promise<void>` — Closes the transport and terminates the queue actor.

---

## `RegisterData`

Container for 16-bit Modbus registers with scalar and string decoders/encoders.

### Constructor & Properties
- `new RegisterData(registers: number[])`
- `length: number` *(getter)* — Number of 16-bit registers.
- `isEmpty(): boolean`
- `asArray(): number[]` — Returns all raw 16-bit registers.

### Decoding Methods
- `getU16(index: number): number` / `getI16(index: number): number` — Throws on out-of-bounds.
- `getU32(index: number, order?: WordOrder): number`
- `getI32(index: number, order?: WordOrder): number`
- `getF32(index: number, order?: WordOrder): number`
- `getF64(index: number, order?: WordOrder): number`
- `getString(index: number, registerCount: number): string` — Decodes ASCII/UTF-8 string across `registerCount` words.
- `u16At(index: number): number` / `i16At(index: number): number` — Safe accessors returning `0` if out-of-bounds.
- Shorthands at index `0` (return `0` / `0.0` on error): `asU16()`, `asI16()`, `asU32Be()`, `asU32Le()`, `asI32Be()`, `asI32Le()`, `asF32Be()`, `asF32Le()`.

### Static Encoding Helpers
- `RegisterData.u32ToRegisters(val: number, order?: WordOrder): number[]`
- `RegisterData.i32ToRegisters(val: number, order?: WordOrder): number[]`
- `RegisterData.f32ToRegisters(val: number, order?: WordOrder): number[]`
- `RegisterData.f64ToRegisters(val: number, order?: WordOrder): number[]`
- `RegisterData.stringToRegisters(s: string): number[]` — Encodes 2 ASCII bytes per 16-bit register.

---

## `ModbusUtils`

Static utility module for Modbus RTU/TCP calculations:

- `ModbusUtils.calculateAdaptiveTimeoutMs(baudRate: number, paddingMs: number): number`
- `ModbusUtils.crc16(data: number[]): number` — Standard Modbus RTU CRC16 checksum.
- `ModbusUtils.checkCrc(frame: number[]): boolean` — Verifies trailing little-endian CRC16 of a raw RTU frame.
- `ModbusUtils.packCoils(values: boolean[]): number[]` — Packs booleans into bytes (8 coils/byte, LSB-first).
- `ModbusUtils.unpackCoils(bytes: number[], quantity: number): boolean[]` — Unpacks bytes into boolean coil states.
