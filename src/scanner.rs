use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use crate::config::{parse_ranges, Config};
use crate::discovery;
use crate::model::{Device, DeviceKind, Edge, UiEvent};

pub fn run(cfg: Config, tx: mpsc::Sender<UiEvent>) {
    let ips = parse_ranges(&cfg.ranges);

    if ips.is_empty() {
        tx.send(UiEvent::Log(format!(
            "Не удалось разобрать диапазоны: {}",
            cfg.ranges
        )))
        .ok();
        tx.send(UiEvent::Done("Нет адресов для сканирования".into()))
            .ok();
        return;
    }

    tx.send(UiEvent::Total(ips.len())).ok();
    tx.send(UiEvent::Log(format!(
        "Начинаю сканирование {} адресов. Потоков: {}",
        ips.len(),
        cfg.concurrency
    )))
    .ok();

    let (job_tx, job_rx) = mpsc::channel::<std::net::IpAddr>();
    let switches = Arc::new(Mutex::new(Vec::new()));

    let concurrency = (cfg.concurrency as usize).max(1).min(256);

    let workers = (0..concurrency)
        .map(|_| {
            let rx = job_rx.clone();
            let tx = tx.clone();
            let switches = switches.clone();
            let cfg = cfg.clone();

            std::thread::spawn(move || {
                while let Ok(ip) = rx.recv() {
                    if let Some(dev) = discovery::probe(ip, &cfg) {
                        tx.send(UiEvent::Device(dev.clone())).ok();

                        if matches!(dev.kind, DeviceKind::Switch | DeviceKind::Router) {
                            if let Some(ip) = dev.ip {
                                switches.lock().unwrap().push(ip);
                            }
                        }
                    }
                }
            })
        })
        .collect::<Vec<_>>();

    drop(job_rx);

    for ip in ips {
        job_tx.send(ip).ok();
    }

    drop(job_tx);

    for w in workers {
        let _ = w.join();
    }

    let switches = switches.lock().unwrap().clone();

    tx.send(UiEvent::Log(format!(
        "Опрашиваю {} свитчей/роутеров для маппинга портов",
        switches.len()
    )))
    .ok();

    for sw in switches {
        let sw_str = sw.to_string();
        let entries = discovery::map_switch(&sw_str, &cfg);

        tx.send(UiEvent::Log(format!(
            "{}: найдено записей ARP: {}",
            sw_str,
            entries.len()
        )))
        .ok();

        for (ip, port) in entries {
            let mut dev = Device::new_from_ip(&ip);
            dev.switch_ip = Some(sw_str.clone());
            dev.switch_port = Some(port.clone());

            tx.send(UiEvent::Device(dev)).ok();

            let edge = Edge {
                id: format!("{}:{}->{}", sw_str, port, ip),
                from: sw_str.clone(),
                to: ip.clone(),
                label: format!("{}:{}", sw_str, port),
                kind: "switch-port".into(),
                source: "snmp".into(),
            };

            tx.send(UiEvent::Edge(edge)).ok();
        }
    }

    tx.send(UiEvent::Done("Сканирование завершено".into())).ok();
}
