use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;

use anyhow::Result;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{PinDriver, Pull};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::http::server::{Configuration as HttpConfig, EspHttpServer};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::Write;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi};
use serde_json::json;

// Wi-Fi credentials are provided via environment variables built into the binary at compile time
const WIFI_SSID: &str = env!("WIFI_SSID");
const WIFI_PASS: &str = env!("WIFI_PASS");
const ALPACA_PORT: u16 = 11111;
const DISCOVERY_PORT: u16 = 32227;
const UNIQUE_ID: &str = "e4b8c1d0-7a2f-4c9e-9b1a-3f5d8e2c4a10";

fn next_tx_id(counter: &AtomicU32) -> u32 {
    counter.fetch_add(1, Ordering::Relaxed)
}

fn send_json<B: AsRef<[u8]>>(
    req: esp_idf_svc::http::server::Request<&mut esp_idf_svc::http::server::EspHttpConnection>,
    body: B,
) -> anyhow::Result<()> {
    let mut resp = req.into_response(200, Some("OK"), &[("Content-Type", "application/json")])?;
    resp.write_all(body.as_ref())?;
    Ok(())
}

fn extract_client_tx_id(uri: &str) -> u32 {
    uri.split('?')
        .nth(1)
        .and_then(|query| {
            query.split('&').find_map(|pair| {
                let mut kv = pair.splitn(2, '=');
                let key = kv.next()?;
                let val = kv.next()?;
                if key.eq_ignore_ascii_case("ClientTransactionID") {
                    val.parse::<u32>().ok()
                } else {
                    None
                }
            })
        })
        .unwrap_or(0)
}

fn main() -> Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;

    // 1. Setup Switch (GPIO 4) and LEDs (GPIO 16 Green, GPIO 17 Red)
    let switch = PinDriver::input(peripherals.pins.gpio4, Pull::Up)?;
    //switch.set_pull(Pull::Up)?;
    let mut green_led = PinDriver::output(peripherals.pins.gpio25)?;
    let mut red_led = PinDriver::output(peripherals.pins.gpio26)?;

    // Shared atomic state across threads
    let is_safe = Arc::new(AtomicBool::new(switch.is_low()));
    let is_connected = Arc::new(AtomicBool::new(false));
    let server_tx_id = Arc::new(AtomicU32::new(1));

    // Set initial LED state immediately before Wi-Fi connects
    if is_safe.load(Ordering::Relaxed) {
        green_led.set_high()?;
        red_led.set_low()?;
    } else {
        green_led.set_low()?;
        red_led.set_high()?;
    }

    // 2. Connect to Wi-Fi
    let mut wifi = BlockingWifi::wrap(
        EspWifi::new(peripherals.modem, sys_loop.clone(), Some(nvs))?,
        sys_loop,
    )?;
    wifi.set_configuration(&Configuration::Client(ClientConfiguration {
        ssid: WIFI_SSID.try_into().unwrap(),
        password: WIFI_PASS.try_into().unwrap(),
        auth_method: AuthMethod::WPA2Personal,
        ..Default::default()
    }))?;
    wifi.start()?;
    wifi.connect()?;
    wifi.wait_netif_up()?;

    let ip_info = wifi.wifi().sta_netif().get_ip_info()?;
    log::info!("Wi-Fi connected! IP address: {}", ip_info.ip);

    // 3. Start Alpaca UDP Discovery Listener (Port 32227)
    thread::spawn(|| {
        let socket = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT))
            .expect("Failed to bind Alpaca discovery UDP socket");
        log::info!("Listening for Alpaca discovery on UDP {}", DISCOVERY_PORT);

        let mut buf = [0u8; 64];
        loop {
            if let Ok((len, src)) = socket.recv_from(&mut buf) {
                if buf[..len].starts_with(b"alpacadiscovery1") {
                    let reply = format!(r#"{{"AlpacaPort":{}}}"#, ALPACA_PORT);
                    let _ = socket.send_to(reply.as_bytes(), src);
                    log::info!("Replied to Alpaca discovery from {}", src);
                }
            }
        }
    });

    // 4. Start Alpaca HTTP REST Server (Port 11111)
    let http_config = HttpConfig {
        http_port: ALPACA_PORT,
        max_uri_handlers: 16,
        ..Default::default()
    };
    let mut server = EspHttpServer::new(&http_config)?;

    // Management: API Versions
    {
        let tx = server_tx_id.clone();
        server.fn_handler("/management/apiversions", Method::Get, move |req| {
            let cid = extract_client_tx_id(req.uri());
            let body = json!({
                "Value": [1],
                "ClientTransactionID": cid,
                "ServerTransactionID": next_tx_id(&tx),
                "ErrorNumber": 0,
                "ErrorMessage": ""
            })
            .to_string();
            send_json(req, &body)?;
            Ok::<(), anyhow::Error>(())
        })?;
    }

    // Management: Server Description
    {
        let tx = server_tx_id.clone();
        server.fn_handler("/management/v1/description", Method::Get, move |req| {
            let cid = extract_client_tx_id(req.uri());
            let body = json!({
                "Value": {
                    "ServerName": "ESP32 Safety Switch",
                    "Manufacturer": "DIY Observatory",
                    "ManufacturerVersion": "1.0.0",
                    "Location": "Observatory"
                },
                "ClientTransactionID": cid,
                "ServerTransactionID": next_tx_id(&tx),
                "ErrorNumber": 0,
                "ErrorMessage": ""
            })
            .to_string();
            send_json(req, &body)?;
            Ok::<(), anyhow::Error>(())
        })?;
    }

    // Management: Configured Devices
    {
        let tx = server_tx_id.clone();
        server.fn_handler("/management/v1/configureddevices", Method::Get, move |req| {
            let cid = extract_client_tx_id(req.uri());
            let body = json!({
                "Value": [{
                    "DeviceName": "ESP32 Hardware Safety Switch",
                    "DeviceType": "SafetyMonitor",
                    "DeviceNumber": 0,
                    "UniqueID": UNIQUE_ID
                }],
                "ClientTransactionID": cid,
                "ServerTransactionID": next_tx_id(&tx),
                "ErrorNumber": 0,
                "ErrorMessage": ""
            })
            .to_string();
            send_json(req, &body)?;
            Ok::<(), anyhow::Error>(())
        })?;
    }

    // SafetyMonitor: GET connected
    {
        let tx = server_tx_id.clone();
        let conn = is_connected.clone();
        server.fn_handler("/api/v1/safetymonitor/0/connected", Method::Get, move |req| {
            let cid = extract_client_tx_id(req.uri());
            let body = json!({
                "Value": conn.load(Ordering::Relaxed),
                "ClientTransactionID": cid,
                "ServerTransactionID": next_tx_id(&tx),
                "ErrorNumber": 0,
                "ErrorMessage": ""
            })
            .to_string();
            send_json(req, &body)?;
            Ok::<(), anyhow::Error>(())
        })?;
    }

    // SafetyMonitor: PUT connected
    {
        let tx = server_tx_id.clone();
        let conn = is_connected.clone();
        server.fn_handler("/api/v1/safetymonitor/0/connected", Method::Put, move |mut req| {
            let cid = extract_client_tx_id(req.uri());
            let mut buf = [0u8; 128];
            let len = req.read(&mut buf).unwrap_or(0);
            let form = String::from_utf8_lossy(&buf[..len]).to_ascii_lowercase();
            if form.contains("connected=true") {
                conn.store(true, Ordering::Relaxed);
            } else if form.contains("connected=false") {
                conn.store(false, Ordering::Relaxed);
            }
            let body = json!({
                "ClientTransactionID": cid,
                "ServerTransactionID": next_tx_id(&tx),
                "ErrorNumber": 0,
                "ErrorMessage": ""
            })
            .to_string();
            send_json(req, &body)?;
            Ok::<(), anyhow::Error>(())
        })?;
    }

    // SafetyMonitor: GET issafe (The core safety endpoint)
    {
        let tx = server_tx_id.clone();
        let safe = is_safe.clone();
        server.fn_handler("/api/v1/safetymonitor/0/issafe", Method::Get, move |req| {
            let cid = extract_client_tx_id(req.uri());
            let body = json!({
                "Value": safe.load(Ordering::Relaxed),
                "ClientTransactionID": cid,
                "ServerTransactionID": next_tx_id(&tx),
                "ErrorNumber": 0,
                "ErrorMessage": ""
            })
            .to_string();
            send_json(req, &body)?;
            Ok::<(), anyhow::Error>(())
        })?;
    }

    // SafetyMonitor: Static metadata endpoints required by N.I.N.A.
    let static_endpoints: &[(&str, serde_json::Value)] = &[
        ("/api/v1/safetymonitor/0/name", json!("ESP32 Hardware Safety Switch")),
        ("/api/v1/safetymonitor/0/description", json!("Physical toggle safety monitor")),
        ("/api/v1/safetymonitor/0/driverinfo", json!("ESP32 Rust Alpaca SafetyMonitor")),
        ("/api/v1/safetymonitor/0/driverversion", json!("1.0")),
        ("/api/v1/safetymonitor/0/interfaceversion", json!(1)),
        ("/api/v1/safetymonitor/0/supportedactions", json!([])),
    ];

    for (path, val) in static_endpoints {
        let tx = server_tx_id.clone();
        let value = val.clone();
        server.fn_handler(path, Method::Get, move |req| {
            let cid = extract_client_tx_id(req.uri());
            let body = json!({
                "Value": value,
                "ClientTransactionID": cid,
                "ServerTransactionID": next_tx_id(&tx),
                "ErrorNumber": 0,
                "ErrorMessage": ""
            })
            .to_string();
           send_json(req, &body)?; 
            Ok::<(), anyhow::Error>(())
        })?;
    }

    log::info!("Alpaca HTTP server running on port {}:{}", ip_info.ip, ALPACA_PORT);

    // 5. Main GPIO & LED Monitoring Loop
    let mut last_state = !is_safe.load(Ordering::Relaxed);
    loop {
        let current_safe = switch.is_low();
        is_safe.store(current_safe, Ordering::Relaxed);

        if current_safe {
            green_led.set_high()?;
            red_led.set_low()?;
        } else {
            green_led.set_low()?;
            red_led.set_high()?;
        }

        if current_safe != last_state {
            log::info!("Switch toggled -> IsSafe = {}", current_safe);
            last_state = current_safe;
        }

        FreeRtos::delay_ms(50);
    }
}