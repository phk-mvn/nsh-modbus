# Polling & Declarative Schemas

This guide covers background periodic polling (`PollingManager`, `PollingTask`) and declarative register mapping (`DeviceSchema`, `SchemaGroup`, `BoundSchema`).

---

## Polling

### Types & Enums

#### `RetryMode`
Backoff strategy on polling task failures.
- `"linear"` *(default)* — `backoffDelayMs * attempt`
- `"exponential"` — `backoffDelayMs * 2^(attempt - 1)`
- `"none"` — No backoff delay between retries

#### `PollingEventKind`
- `"data"` — Telemetry registers received successfully
- `"error"` — Communication error occurred during polling

#### `PollingEvent`
```ts
interface PollingEvent {
  kind: PollingEventKind;
  taskId: string;
  registers?: number[]; // Present when kind === "data"
  error?: string;       // Present when kind === "error"
}
```

---

### `PollingTask`

Fluent builder defining a periodic polling task.

#### Constructors
- `new PollingTask(id: string, intervalMs: number, action: () => number[])` — Creates a task from a synchronous callback returning register values.
- `PollingTask.readHoldingRegisters(id: string, intervalMs: number, client: ModbusClient, address: number, quantity: number): PollingTask` — Periodically reads holding registers (FC 03).
- `PollingTask.readInputRegisters(id: string, intervalMs: number, client: ModbusClient, address: number, quantity: number): PollingTask` — Periodically reads input registers (FC 04).

#### Properties
- `id: string` *(getter)*
- `intervalMs: number` *(getter)*

#### Builder Methods (chainable, return `PollingTask`)
- `addReadHoldingRegisters(client: ModbusClient, address: number, quantity: number): PollingTask` — Appends a sequential FC 03 read in the same poll tick.
- `addReadInputRegisters(client: ModbusClient, address: number, quantity: number): PollingTask` — Appends a sequential FC 04 read in the same poll tick.
- `addAction(action: () => number[]): PollingTask` — Appends a sequential synchronous action in the same poll tick.
- `shouldRun(pred: () => boolean): PollingTask` — Predicate evaluated before each tick to decide whether to run.
- `priority(priority: number): PollingTask` — Numerical priority (lower values = higher priority, default: `10`).
- `retryMode(mode: RetryMode): PollingTask` — Default: `"linear"`.
- `maxRetries(retries: number): PollingTask` — Default: `3`.
- `backoffDelayMs(delayMs: number): PollingTask` — Base backoff delay in ms (default: `1000`).
- `immediate(immediate: boolean): PollingTask` — Run immediately upon registration (default: `false`).
- `onData(handler: (data: RegisterData) => void): PollingTask`
- `onError(handler: (error: string) => void): PollingTask`
- `onRetry(handler: (error: string, actionIndex: number, retryAttempt: number) => void): PollingTask`
- `onStateChange(handler: (isHealthy: boolean) => void): PollingTask`

---

### `PollingManager`

Thread-safe manager coordinating concurrent polling tasks and event broadcasting. Typically obtained via `controller.getPollingManager(transportId)` or instantiated standalone with `new PollingManager(eventCapacity?)`.

- `new PollingManager(eventCapacity?: number)` — Default capacity: `256`.
- `setInterTaskDelayMs(delayMs: number): Promise<void>` — Minimum pause between tasks in ms.
- `interTaskDelayMs(): Promise<number>`
- `addTask(task: PollingTask): Promise<void>`
- `pollHoldingRegisters(client: ModbusClient, id: string, address: number, quantity: number, intervalMs: number): Promise<void>`
- `pollInputRegisters(client: ModbusClient, id: string, address: number, quantity: number, intervalMs: number): Promise<void>`
- `pauseTask(id: string): Promise<void>`
- `resumeTask(id: string): Promise<void>`
- `restartTask(id: string): Promise<void>`
- `setTaskIntervalMs(id: string, intervalMs: number): Promise<void>`
- `isTaskRunning(id: string): Promise<boolean>`
- `isTaskPaused(id: string): Promise<boolean>`
- `hasTask(id: string): Promise<boolean>`
- `getTaskIds(): Promise<string[]>`
- `pauseAll(): Promise<void>` / `pauseAllTasks(): Promise<void>`
- `resumeAll(): Promise<void>` / `resumeAllTasks(): Promise<void>`
- `stopAllTasks(): Promise<void>`
- `clearAll(): Promise<void>`
- `removeTask(id: string): Promise<void>`
- `subscribe(onEvent: (event: PollingEvent) => void): Promise<Subscription>`

#### Example: Subscribing to `PollingManager` Events
```tsx
const manager = await controller.getPollingManager(transportId);
const sub = await manager.subscribe((event) => {
  if (event.kind === "data") {
    console.log(event.taskId, event.registers);
  } else {
    console.error(event.taskId, event.error);
  }
});

// Later:
sub.unsubscribe();
```

---

## Declarative Schemas

### Types & Enums

#### `TableKind`
Modbus memory table classification.
- `"holding"` *(default)* — Read/write 16-bit registers (FC 03 / 06 / 16)
- `"input"` — Read-only 16-bit registers (FC 04)
- `"coil"` — Read/write single-bit coils (FC 01 / 05 / 15)
- `"discrete"` — Read-only single-bit discrete inputs (FC 02)

#### `FieldType`
Scalar field types for schemas (for strings and bitmasks, use `addStringField` / `addBitmaskField`).
- `"bool"` — 1-bit boolean flag
- `"u16"` — Unsigned 16-bit integer (1 register)
- `"i16"` — Signed 16-bit integer (1 register)
- `"u32"` — Unsigned 32-bit integer (2 registers)
- `"i32"` — Signed 32-bit integer (2 registers)
- `"f32"` — IEEE 754 32-bit float (2 registers)
- `"f64"` — IEEE 754 64-bit double (4 registers)

---

### `SchemaGroup`

Contiguous block of registers read and decoded in a single Modbus transaction.

- `new SchemaGroup(name: string, address: number, table?: TableKind, wordOrder?: WordOrder)`
- Properties: `name: string`, `address: number`, `table: TableKind`, `wordOrder: WordOrder` *(getters)*
- `addSubfield(name: string, offset: number, fieldType: FieldType): SchemaGroup` — Adds a scalar subfield at `offset` registers from the group base address.
- `addBitSubfield(name: string, offset: number, bit: number): SchemaGroup` — Adds a boolean subfield targeting bit `0..=15` at `offset`.
- `addStringSubfield(name: string, offset: number, registerCount: number): SchemaGroup` — Adds a fixed-length string subfield.
- `addBitmaskSubfield(name: string, offset: number, bits: Record<string, number>): SchemaGroup` — Maps flag names to bit indices `0..=15`.
- `totalRegisters(): number` — Total number of consecutive 16-bit registers spanned by this group.
- `decodeGroup(data: RegisterData): Record<string, unknown>` — Decodes a `RegisterData` buffer into an object of named subfield values.

---

### `DeviceSchema`

Complete declarative specification of a device's registers, fields, and groups.

- `new DeviceSchema(defaultWordOrder?: WordOrder)`
- `defaultWordOrder: WordOrder` *(getter)*
- `addField(name: string, address: number, table: TableKind, fieldType: FieldType): DeviceSchema`
- `addBitField(name: string, address: number, table: TableKind, bit: number): DeviceSchema`
- `addStringField(name: string, address: number, table: TableKind, registerCount: number): DeviceSchema`
- `addBitmaskField(name: string, address: number, table: TableKind, bits: Record<string, number>): DeviceSchema`
- `addGroup(group: SchemaGroup): DeviceSchema`
- `hasField(name: string): boolean`
- `hasGroup(name: string): boolean`
- `fieldNames(): string[]`
- `groupNames(): string[]`

---

### `BoundSchema`

Active binding between a `DeviceSchema` and a `ModbusClient` for named reads and writes.

- `new BoundSchema(client: ModbusClient, schema: DeviceSchema)`
- Properties: `client: ModbusClient`, `schema: DeviceSchema` *(getters)*
- `readField(name: string): Promise<unknown>` — Reads a standalone field or `"group.subfield"` path.
- `readGroup(name: string): Promise<Record<string, unknown>>` — Reads and decodes an entire contiguous group in one Modbus transaction.
- `writeField(name: string, value: unknown): Promise<void>` — Encodes and writes a standalone field or `"group.subfield"` path.
- `writeGroup(name: string, values: Record<string, unknown>): Promise<void>` — Encodes and writes multiple subfields of a holding-register group.

#### Example: Bitmask & Group Writes
```tsx
const statusGroup = new SchemaGroup("status", 10, "holding")
  .addBitmaskSubfield("flags", 0, { running: 0, fault: 1, ready: 2 })
  .addStringSubfield("label", 1, 4);

const schema = new DeviceSchema("bigEndian").addGroup(statusGroup);
const bound = new BoundSchema(client, schema);

const status = await bound.readGroup("status");
// status => { flags: { running: true, fault: false, ready: true }, label: "PUMP1" }

await bound.writeGroup("status", {
  flags: { running: false, fault: false, ready: true },
  label: "PUMP2",
});
```
