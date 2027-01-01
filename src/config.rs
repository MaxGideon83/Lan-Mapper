use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub ranges: String,
    pub snmp_community: String,
    pub concurrency: u32,
    pub timeout_ms: u32,
    pub monitoring: bool,
    pub monitor_interval_secs: u32,
    pub export_dir: String,
    pub png_scale: u32,
    pub fallback: bool,
    pub nmap: bool,
    pub save_history: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ranges: "192.168.1.0/24".into(),
            snmp_community: "public".into(),
            concurrency: 32,
            timeout_ms: 500,
            monitoring: false,
            monitor_interval_secs: 30,
            export_dir: default_export_dir().to_string_lossy().to_string(),
            png_scale: 2,
            fallback: true,
            nmap: false,
            save_history: true,
        }
    }
}

fn default_config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("lan-mapper")
}

fn default_data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("lan-mapper")
}

fn default_export_dir() -> PathBuf {
    default_data_dir().join("exports")
}

pub fn config_path() -> PathBuf {
    default_config_dir().join("config.toml")
}

pub fn load_config() -> Config {
    let path = config_path();
    if let Ok(s) = std::fs::read_to_string(&path) {
        return toml::from_str(&s).unwrap_or_default();
    }
    Config::default()
}

pub fn save_config(cfg: &Config) -> Result<(), String> {
    let path = config_path();

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }

    let s = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, s).map_err(|e| e.to_string())
}

pub fn parse_ranges(input: &str) -> Vec<IpAddr> {
    let mut out = Vec::new();

    for part in input.split(|c| c == ',' || c == ' ') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }

        if let Some((net, bits)) = p.split_once('/') {
            if let Some(ips) = cidr_ips(net, bits) {
                out.extend(ips);
            }
        } else if let Some((a, b)) = p.split_once('-') {
            if let Some(ips) = range_ips(a, b) {
                out.extend(ips);
            }
        } else if let Ok(ip) = p.parse::<IpAddr>() {
            out.push(ip);
        }
    }

    out.sort_by(|a, b| a.to_string().cmp(&b.to_string()));
    out.dedup();
    out
}

fn cidr_ips(net: &str, bits: &str) -> Option<Vec<IpAddr>> {
    let base = ipv4_to_u32(net)?;
    let bits = bits.parse::<u32>().ok()?;

    if bits < 1 || bits > 32 {
        return None;
    }

    let mask = if bits == 32 {
        0xFFFF_FFFF
    } else {
        0xFFFF_FFFF << (32 - bits)
    };

    let start = base & mask;
    let end = start | !mask;

    let mut out = Vec::new();

    for x in start..=end {
        if bits < 31 && (x == start || x == end) {
            continue;
        }

        if let Ok(ip) = u32_to_ipv4(x).parse::<IpAddr>() {
            out.push(ip);
        }
    }

    Some(out)
}

fn range_ips(a: &str, b: &str) -> Option<Vec<IpAddr>> {
    let a = ipv4_to_u32(a.trim())?;
    let b = ipv4_to_u32(b.trim())?;

    if a > b {
        return None;
    }

    let mut out = Vec::new();
    for x in a..=b {
        if let Ok(ip) = u32_to_ipv4(x).parse::<IpAddr>() {
            out.push(ip);
        }
    }

    Some(out)
}

fn ipv4_to_u32(s: &str) -> Option<u32> {
    let parts: Vec<u8> = s
        .split('.')
        .map(|p| p.trim().parse::<u8>().ok())
        .collect::<Option<Vec<u8>>>()?;

    if parts.len() != 4 {
        return None;
    }

    Some(
        parts[0] as u32
            | (parts[1] as u32) << 8
            | (parts[2] as u32) << 16
            | (parts[3] as u32) << 24,
    )
}

fn u32_to_ipv4(v: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        v & 255,
        (v >> 8) & 255,
        (v >> 16) & 255,
        (v >> 24) & 255
    )
}
