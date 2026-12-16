# Scanner, Emulator, Diagnostics & Plugins

This guide covers network/bus discovery (`ModbusScanner`), offline simulation (`SlaveEmulator`), traffic sniffing (`TrafficSniffer`), connection trackers (`DeviceConnectionTracker`, `PortConnectionTracker`), and custom function code plugins (`ModbusPlugin`).

---

## `ModbusScanner`

Device discovery and network scanning utilities for Modbus RTU buses and TCP subnets.

### Types & Enums

#### `ScanProfile`
- `"quick"` *(default)* — Standard baud rates (`9600..115200`), shorter padding (`5ms`)
- `"deep"` — Broad sweep down to `1200` baud, padding (`10ms`)
- `"custom"` — Custom configuration

#### `DiscoveredDevice` & `ScanStats` & `ScanReport`
```ts
interface DiscoveredDevice {
  target: string;     // e.g. "RTU Slave 5" or "192.168.1.50:502 (Unit 1)"
  slaveId: number;
  latencyMs: number;
}

interface ScanStats {
  totalProbed: number;
  discoveredCount: number;
  durationMs: number;
}

interface ScanReport {
  devices: DiscoveredDevice[];
  durationMs: number;
  stats: ScanStats;
}
```

### Methods
- `ModbusScanner.calculateAdaptiveTimeoutMs(baudRate: number, paddingMs: number): number` — Computes `ceil(264000 / baudRate + paddingMs)`.
- `ModbusScanner.defaultBaudRates(profile: ScanProfile): number[]`
- `ModbusScanner.defaultPaddingMs(profile: ScanProfile): number`
- `ModbusScanner.scanRtu(controller: TransportController, transportId: string, startSlaveId: number, endSlaveId: number, timeoutPerDeviceMs: number): Promise<ScanReport>`
- `ModbusScanner.scanRtuProfile(controller: TransportController, transportId: string, startSlaveId: number, endSlaveId: number, baudRate: number, profile?: ScanProfile, onProgress?: (slaveId: number, probed: number, total: number) => void): Promise<ScanReport>`
- `ModbusScanner.scanTcp(hosts: string[], port?: number, unitId?: number, timeoutMs?: number, maxConcurrency?: number): Promise<ScanReport>`

#### Example
```tsx
import { TransportController, ModbusScanner } from "nsh-modbus";

const controller = new TransportController();
const port = await controller.addRtu("/dev/ttyUSB0", 9600);

const report = await ModbusScanner.scanRtuProfile(
  controller,
  port,
  1,
  32,
  9600,
  "quick",
  (slaveId, probed, total) => {
    console.log(`Scanning ${slaveId} (${probed}/${total})`);
  }
);

console.log("Found devices:", report.devices);
```

---

## `SlaveEmulator`

In-memory Modbus RTU/TCP slave emulator for testing and offline simulation.

### Types & Enums

#### `EmulatorRegisterType`
- `"holding"` | `"input"` | `"coil"` | `"discrete"`

#### `ExceptionCode`
- `"illegalFunction"` (`0x01`)
- `"illegalDataAddress"` (`0x02`)
- `"illegalDataValue"` (`0x03`)
- `"slaveDeviceFailure"` (`0x04`)
- `"acknowledge"` (`0x05`)
- `"slaveDeviceBusy"` (`0x06`)
- `"memoryParityError"` (`0x08`)
- `"gatewayPathUnavailable"` (`0x0A`)
- `"gatewayTargetDeviceFailed"` (`0x0B`)

#### `InfinityChangeParams`
```ts
interface InfinityChangeParams {
  registerType: EmulatorRegisterType;
  address: number;
  min: number;
  max: number;
  intervalMs: number;
  step?: number; // Default: 1
}
```

### Methods & Properties
- `new SlaveEmulator(slaveId: number, framing?: FramingKind)`
- Properties: `slaveId: number`, `framing: FramingKind` *(getters)*
- `setHoldingRegister(address: number, value: number): Promise<void>`
- `getHoldingRegister(address: number): Promise<number | null>`
- `setInputRegister(address: number, value: number): Promise<void>`
- `setCoil(address: number, value: boolean): Promise<void>`
- `setDiscreteInput(address: number, value: boolean): Promise<void>`
- `setResponseLatencyMs(latencyMs: number): Promise<void>`
- `getResponseLatencyMs(): Promise<number>`
- `setException(functionCode: number, address: number, exception: ExceptionCode): Promise<void>`
- `setRawException(functionCode: number, address: number, exceptionCode: number): Promise<void>`
- `clearException(functionCode: number, address: number): Promise<void>`
- `infinityChange(params: InfinityChangeParams): Promise<void>` — Starts periodic value fluctuation.
- `stopInfinityChange(registerType: EmulatorRegisterType, address: number): Promise<void>`
- `stopAllInfinityChange(): Promise<void>`
- `clearAll(): Promise<void>` — Resets all registers, coils, simulations, and exceptions.

#### Example
```tsx
import { SlaveEmulator, ModbusClient } from "nsh-modbus";

const emu = new SlaveEmulator(1, "rtu");
await emu.setHoldingRegister(0, 100);
await emu.infinityChange({
  registerType: "holding",
  address: 1,
  min: 10,
  max: 50,
  intervalMs: 250,
  step: 5,
});

const client = await ModbusClient.fromEmulator(emu);
const regs = await client.readHoldingRegisters(0, 2);
console.log(regs.asArray());
```

---

## Traffic Sniffing & Subscriptions

### `Subscription`
Handle returned by `subscribe*` / `set*Handler` methods.
- `unsubscribe(): void` — Cancels the subscription and stops invoking the callback.

### `TrafficSniffer`
Passive sniffer capturing raw transmitted (`"tx"`) and received (`"rx"`) Modbus frames.

```ts
type Direction = "tx" | "rx";

interface SniffedFrame {
  timestampMs: number;
  direction: Direction;
  data: number[];
  hex: string; // e.g. "01 03 00 00 00 02 C4 0B"
}
```

- `new TrafficSniffer(capacity?: number)` — Default capacity: `256`.
- `record(direction: Direction, data: number[]): void`
- `subscribe(onFrame: (frame: SniffedFrame) => void): Subscription`

---

## Connection Trackers

### Types & Enums

#### `ConnectionErrorType`
`"unknownError"` | `"portClosed"` | `"timeout"` | `"crcError"` | `"connectionLost"` | `"deviceOffline"` | `"maxReconnect"` | `"manualDisconnect"` | `"destroyed"`

#### `ConnectionErrorInfo`
```ts
interface ConnectionErrorInfo {
  errorType: string;
  message: string;
}
```

#### `DeviceConnectionState` & `PortConnectionState`
```ts
interface DeviceConnectionState {
  slaveId: number;
  isConnected: boolean;
  error?: ConnectionErrorInfo;
  timestampMs: number;
}

interface PortConnectionState {
  isConnected: boolean;
  slaveIds: number[];
  error?: ConnectionErrorInfo;
  timestampMs: number;
}
```

### `DeviceConnectionTracker`
Tracks online/offline states of individual slave devices with debounce logic.
- `new DeviceConnectionTracker(debounceMs?: number)` — Default: `500`.
- `setHandler(handler: (slaveId: number, isConnected: boolean, error?: ConnectionErrorInfo) => void): Promise<Subscription>`
- `removeHandler(): Promise<void>`
- `notifyConnected(slaveId: number): Promise<void>`
- `notifyDisconnected(slaveId: number, errorType: ConnectionErrorType, message: string): Promise<void>`
- `getState(slaveId: number): Promise<DeviceConnectionState | null>`
- `getConnectedSlaveIds(): Promise<number[]>`

### `PortConnectionTracker`
Tracks online/offline state of a physical communication port with debounce logic.
- `new PortConnectionTracker(debounceMs?: number)` — Default: `300`.
- `setHandler(handler: (isConnected: boolean, slaveIds: number[], error?: ConnectionErrorInfo) => void): Promise<Subscription>`
- `removeHandler(): Promise<void>`
- `notifyConnected(slaveIds: number[]): Promise<void>`
- `notifyDisconnected(errorType: ConnectionErrorType, message: string): Promise<void>`
- `getState(): Promise<PortConnectionState>`

---

## `ModbusPlugin`

Plugin container for registering custom or proprietary Modbus function codes directly from TSX.

- `new ModbusPlugin(name: string)`
- `name: string` *(getter)*
- `addFunction(name: string, buildRequest: (args: number[]) => number[], parseResponse: (responsePdu: number[]) => number[]): ModbusPlugin`
- `functionNames(): string[]`

#### Example
```tsx
import { ModbusPlugin, ModbusClient } from "nsh-modbus";

const customPlugin = new ModbusPlugin("vendor-ext").addFunction(
  "readDeviceId",
  (args) => [0x2b, 0x0e, 0x01, args[0] ?? 0x00],
  (responsePdu) => responsePdu.slice(2)
);

const client = await ModbusClient.tcp("127.0.0.1:502", 1);
client.usePlugin(customPlugin);

const infoBytes = await client.executeCustomFunction("readDeviceId", [0x00]);
console.log("Vendor response:", infoBytes);
```
