use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::discovery;
use crate::model::{Device, DeviceKind, Edge, UiEvent};
use crate::storage;

pub fn run(cfg: Config, stop: Arc<AtomicBool>, tx: mpsc::Sender<UiEvent>) {
    while !stop.load(Ordering::SeqCst) {
        let state = storage::load(&cfg).unwrap_or_default();

        for d in &state.devices {
            if let Some(ip) = d.ip {
                let online = discovery::is_alive(ip, &cfg);
                tx.send(UiEvent::Monitor {
                    id: d.id(),
                    online,
                })
                .ok();
            }
        }

        for d in &state.devices {
            if !matches!(d.kind, DeviceKind::Switch | DeviceKind::Router) {
                continue;
            }

            if let Some(ip) = d.ip {
                let sw = ip.to_string();
                let entries = discovery::map_switch(&sw, &cfg);

                for (ip2, port) in entries {
                    let mut dev = Device::new_from_ip(&ip2);
                    dev.switch_ip = Some(sw.clone());
                    dev.switch_port = Some(port.clone());

                    tx.send(UiEvent::Device(dev)).ok();

                    tx.send(UiEvent::Edge(Edge {
                        id: format!("{}:{}->{}", sw, port, ip2),
                        from: sw.clone(),
                        to: ip2,
                        label: format!("{}:{}", sw, port),
                        kind: "switch-port".into(),
                        source: "monitor".into(),
                    }))
                    .ok();
                }
            }
        }

        let sleep = Duration::from_secs(cfg.monitor_interval_secs.max(5));
        let start = Instant::now();

        while !stop.load(Ordering::SeqCst) && start.elapsed() < sleep {
            thread::sleep(Duration::from_millis(200));
        }
    }
}
