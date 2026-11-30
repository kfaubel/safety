fn main() {
    embuild::espidf::sysenv::output();
    
    // Load .env.local file if it exists
    if let Ok(content) = std::fs::read_to_string(".env.local") {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                println!("cargo:rustc-env={}={}", key.trim(), value.trim());
            }
        }
    } else {
        // Fallback to environment variables if .env.local doesn't exist
        if let Ok(ssid) = std::env::var("WIFI_SSID") {
            println!("cargo:rustc-env=WIFI_SSID={}", ssid);
        }
        if let Ok(pass) = std::env::var("WIFI_PASS") {
            println!("cargo:rustc-env=WIFI_PASS={}", pass);
        }
    }
}
