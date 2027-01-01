use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    Unknown,
    Endpoint,
    Switch,
    Router,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub ip: Option<IpAddr>,
    pub mac: Option<String>,
    pub hostname: String,
    pub kind: DeviceKind,
    pub online: bool,
    pub switch_ip: Option<String>,
    pub switch_port: Option<String>,
    pub vlan: Option<String>,
    pub services: Vec<String>,
    pub sources: Vec<String>,
    pub last_seen: String,
}

impl Device {
    pub fn new_from_ip(ip: &str) -> Self {
        Self {
            ip: ip.parse().ok(),
            mac: None,
            hostname: ip.to_string(),
            kind: DeviceKind::Unknown,
            online: true,
            switch_ip: None,
            switch_port: None,
            vlan: None,
            services: Vec::new(),
            sources: Vec::new(),
            last_seen: now_iso(),
        }
    }

    pub fn id(&self) -> String {
        if let Some(ip) = self.ip {
            return ip.to_string();
        }
        if let Some(mac) = &self.mac {
            return mac.clone();
        }
        self.hostname.clone()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: String,
    pub kind: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MapState {
    pub devices: Vec<Device>,
    pub edges: Vec<Edge>,
    pub saved_at: String,
}

impl MapState {
    pub fn upsert_device(&mut self, d: Device) {
        let id = d.id();

        if let Some(existing) = self.devices.iter_mut().find(|x| x.id() == id) {
            if !d.hostname.is_empty() && existing.hostname != d.hostname {
                existing.hostname = d.hostname;
            }

            existing.mac = d.mac.or_else(|| existing.mac.take());
            existing.kind = d.kind;
            existing.online = d.online;

            for s in d.services.iter() {
                if !existing.services.contains(s) {
                    existing.services.push(s.clone());
                }
            }

            for s in d.sources.iter() {
                if !existing.sources.contains(s) {
                    existing.sources.push(s.clone());
                }
            }

            if d.switch_ip.is_some() {
                existing.switch_ip = d.switch_ip;
            }

            if d.switch_port.is_some() {
                existing.switch_port = d.switch_port;
            }

            if d.vlan.is_some() {
                existing.vlan = d.vlan;
            }

            existing.last_seen = d.last_seen;
        } else {
            self.devices.push(d);
        }
    }

    pub fn upsert_edge(&mut self, e: Edge) {
        if !self.edges.iter().any(|x| x.id == e.id) {
            self.edges.push(e);
        }
    }
}

#[derive(Debug, Clone)]
pub enum UiEvent {
    Total(usize),
    Device(Device),
    Edge(Edge),
    Log(String),
    Done(String),
    Monitor {
        id: String,
        online: bool,
    },
}

pub fn now_iso() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default()
}
