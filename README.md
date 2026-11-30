# Alpaca Safety Switch (ESP32 WROOM-32)

This project implements an ASCOM Alpaca `SafetyMonitor` on an ESP32 using **Wi-Fi networking**.
It exposes safety state from a physical switch so N.I.N.A. can pause/resume actions based on safe/unsafe conditions.

> Scope note: this project uses Wi-Fi only (not TCP/IP over USB).

## What this firmware does

- Connects to Wi-Fi using credentials from environment variables set at compile time.
- Listens for Alpaca UDP discovery on port `32227`.
- Hosts Alpaca HTTP/REST endpoints on port `11111`.
- Reads a hardware switch on `GPIO4` (`LOW` = safe, `HIGH` = unsafe).
- Drives LEDs:
  - Green LED on `GPIO25` (safe)
  - Red LED on `GPIO26` (unsafe)

## To Do
- Test with an ESP32-S3 mini board (Waveshare ESP32-S3 Mini with an ESP32-S3FH4R2 Dual-Core Processor) 
- Switch to using the TCP/IP over USB pathway to eliminate the dependency on Wi-Fi for local connections.

## Prerequisites (Windows)

1. Install Visual Studio Build Tools:
   - Desktop development with C++
2. Install Rust via `rustup-init.exe` from [rustup.rs](https://rustup.rs)
3. Install Espressif Rust toolchain + helpers
4. Install Python 3.12 via winget (or your preferred method) since it is required by the Espressif Rust toolchain.

```
cargo install espup --locked
espup install
cargo install cargo-generate
cargo install espflash --locked
cargo install ldproxy

winget install -e --id Python.Python.3.12
```

### To use git bash
```
cat << 'EOF' > ~/export-esp.sh
export LIBCLANG_PATH="C:\Users\ken\.rustup\toolchains\esp\xtensa-esp32-elf-clang\esp-clang\bin"
export PATH="$HOME/.rustup/toolchains/esp/xtensa-esp-elf/xtensa-esp32-elf-clang/esp-clang/bin:$PATH"
export PATH="$HOME/.rustup/toolchains/esp/xtensa-esp-elf/bin:$PATH"
export PATH="$HOME/AppData/Local/Programs/Python/Python312:$HOME/AppData/Local/Programs/Python/Python312/Scripts:$PATH"
export MSYS_NO_PATHCONV=1export PATH="/c/Users/ken/.rustup/toolchains/esp/xtensa-esp32-elf-clang/esp-clang/bin:$PATH"
EOF

echo 'source "$HOME/export-esp.sh"' >> ~/.bashrc
```

4. Verify tools:

```
rustc --version
cargo --version
espflash --version
rustup toolchain list
```

You should see an `esp` toolchain listed.

## Configure Wi-Fi credentials (keep secrets out of GitHub)

Create a local-only file named `.env.local` in the project root:

```env
WIFI_SSID=your_wifi_name
WIFI_PASS=your_wifi_password
```

- `.env.local` is gitignored.
- `build.rs` reads `.env.local` at build time.
- `src/main.rs` uses `env!("WIFI_SSID")` and `env!("WIFI_PASS")`.

How it works:
- [build.rs](C:/safety/build.rs) reads `.env.local` during build and exports `WIFI_SSID` / `WIFI_PASS`.
- [main.rs](C:/safety/src/main.rs) compiles those values into the firmware via `env!()`.

---

## Hardware wiring

- **Safety switch**: `GPIO4` to `GND`
  - closed (`LOW`) => safe
  - open (`HIGH`) => unsafe (fail-safe default)
- **Green LED**: `GPIO25` -> 220–330 ohm resistor -> LED anode, LED cathode -> `GND`
- **Red LED**: `GPIO26` -> 220–330 ohm resistor -> LED anode, LED cathode -> `GND`

## Deploy / flash to ESP32

Flash and run serial monitor:

```
cargo run
```

If flashing stalls at `Connecting...`, enter bootloader mode manually:
1. Press and hold **BOOT** (IO0).
2. Keep holding until flashing starts (`Chip type: esp32` / progress appears).
3. Release BOOT.

Optional hardware improvement from the setup notes:
- Add a **10µF capacitor** between **EN** (+) and **GND** (-) to improve auto-bootloader reliability.

## How Alpaca works in this project

### Discovery

N.I.N.A. finds the device via Alpaca discovery:
- the ESP32 listens for UDP packets on port `32227`,
- when it receives `alpacadiscovery1`, it replies:

```json
{"AlpacaPort":11111}
```

### REST API transport

After discovery, N.I.N.A. calls HTTP endpoints on port `11111`.

Responses follow Alpaca envelope fields:
- `Value`
- `ClientTransactionID`
- `ServerTransactionID`
- `ErrorNumber`
- `ErrorMessage`

### Implemented management endpoints

- `GET /management/apiversions` -> `Value: [1]`
- `GET /management/v1/description` -> server metadata
- `GET /management/v1/configureddevices` -> one `SafetyMonitor` at device `0`

Example configured devices payload:

```json
{
  "Value": [
    {
      "DeviceName": "ESP32 Hardware Safety Switch",
      "DeviceType": "SafetyMonitor",
      "DeviceNumber": 0,
      "UniqueID": "e4b8c1d0-7a2f-4c9e-9b1a-3f5d8e2c4a10"
    }
  ],
  "ClientTransactionID": 0,
  "ServerTransactionID": 1,
  "ErrorNumber": 0,
  "ErrorMessage": ""
}
```

### Implemented SafetyMonitor endpoints

- `PUT /api/v1/safetymonitor/0/connected`
  - accepts form data with `Connected=true` or `Connected=false`
- `GET /api/v1/safetymonitor/0/connected`
- `GET /api/v1/safetymonitor/0/issafe` (core endpoint)
- static metadata endpoints:
  - `/api/v1/safetymonitor/0/name`
  - `/api/v1/safetymonitor/0/description`
  - `/api/v1/safetymonitor/0/driverinfo`
  - `/api/v1/safetymonitor/0/driverversion`
  - `/api/v1/safetymonitor/0/interfaceversion`
  - `/api/v1/safetymonitor/0/supportedactions`

Example `issafe` response:

```json
{
  "Value": true,
  "ClientTransactionID": 42,
  "ServerTransactionID": 105,
  "ErrorNumber": 0,
  "ErrorMessage": ""
}
```

## Runtime sequence

1. ESP32 boots and reads switch state.
2. LEDs reflect state immediately.
3. Device connects to Wi-Fi.
4. UDP discovery and HTTP server start.
5. N.I.N.A. discovers/connects and polls `issafe`.
6. Physical switch changes propagate to N.I.N.A. safe/unsafe state.

