use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;

use eframe::egui;

use crate::config::{self, Config};
use crate::discovery;
use crate::export;
use crate::model::{MapState, UiEvent};
use crate::monitor;
use crate::scanner;
use crate::storage;

pub struct App {
    config: Config,
    show_advanced: bool,
    advanced_ranges: String,

    search: String,
    search_result: String,

    state: MapState,
    scanning: bool,
    scan_total: usize,
    scan_done: usize,

    tx: Option<mpsc::Sender<UiEvent>>,
    rx: Option<mpsc::Receiver<UiEvent>>,

    monitor_handle: Option<JoinHandle<()>>,
    monitor_stop: Option<Arc<AtomicBool>>,

    log: String,
}

impl App {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let config = config::load_config();
        let state = storage::load(&config).unwrap_or_default();

        let (tx, rx) = mpsc::channel();

        let log = if state.devices.is_empty() {
            "Готово. Задайте подсеть в Расширенном режиме и нажмите Scan.".to_string()
        } else {
            format!(
                "Загружено устройств: {}, связей: {}.",
                state.devices.len(),
                state.edges.len()
            )
        };

        Self {
            advanced_ranges: config.ranges.clone(),
            show_advanced: false,
            search: String::new(),
            search_result: String::new(),
            state,
            scanning: false,
            scan_total: 0,
            scan_done: 0,
            tx: Some(tx),
            rx: Some(rx),
            monitor_handle: None,
            monitor_stop: None,
            log,
        }
    }

    fn monitor_running(&self) -> bool {
        self.monitor_stop.is_some()
    }

    fn start_scan(&mut self) {
        self.scanning = true;
        self.scan_total = 0;
        self.scan_done = 0;

        if let Err(e) = config::save_config(&self.config) {
            self.log.push_str(&format!("Ошибка сохранения config: {}\n", e));
        }

        let cfg = self.config.clone();
        let tx = self.tx.clone().unwrap();

        std::thread::spawn(move || scanner::run(cfg, tx));
    }

    fn start_monitor(&mut self) {
        if self.monitor_stop.is_some() {
            return;
        }

        self.config.monitoring = true;

        if let Err(e) = config::save_config(&self.config) {
            self.log.push_str(&format!("Ошибка сохранения config: {}\n", e));
        }

        let cfg = self.config.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let tx = self.tx.clone().unwrap();

        let handle = std::thread::spawn(move || monitor::run(cfg, stop2, tx));

        self.monitor_stop = Some(stop);
        self.monitor_handle = Some(handle);
        self.log.push_str("Мониторинг включён.\n");
    }

    fn stop_monitor(&mut self) {
        self.config.monitoring = false;

        if let Err(e) = config::save_config(&self.config) {
            self.log.push_str(&format!("Ошибка сохранения config: {}\n", e));
        }

        if let Some(flag) = self.monitor_stop.take() {
            flag.store(true, Ordering::SeqCst);
        }

        if let Some(h) = self.monitor_handle.take() {
            let _ = h.join();
        }

        self.log.push_str("Мониторинг остановлен.\n");
    }

    fn apply_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Total(t) => {
                self.scan_total = t;
            }

            UiEvent::Device(d) => {
                let id = d.id();
                let online = d.online;

                self.state.upsert_device(d);

                if self.scan_done < self.scan_total {
                    self.scan_done += 1;
                }

                self.log.push_str(&format!("device: {} online={}\n", id, online));
            }

            UiEvent::Edge(e) => {
                self.state.upsert_edge(e);
            }

            UiEvent::Log(msg) => {
                self.log.push_str(&msg);
                self.log.push('\n');
            }

            UiEvent::Done(msg) => {
                self.scanning = false;
                self.log.push_str(&format!("{}\n", msg));

                if let Err(e) = storage::save(&self.config, &self.state) {
                    self.log.push_str(&format!("Ошибка сохранения state: {}\n", e));
                }

                if self.config.save_history {
                    if let Err(e) = storage::save_history(&self.config, &self.state) {
                        self.log.push_str(&format!("Ошибка сохранения history: {}\n", e));
                    }
                }
            }

            UiEvent::Monitor { id, online } => {
                if let Some(d) = self.state.devices.iter_mut().find(|d| d.id() == id) {
                    if d.online != online {
                        self.log.push_str(&format!(
                            "monitor: {} -> {}\n",
                            id,
                            if online { "online" } else { "offline" }
                        ));
                    }
                    d.online = online;
                }
            }
        }
    }

    fn save_settings(&mut self) {
        self.config.ranges = self.advanced_ranges.trim().to_string();

        if let Err(e) = config::save_config(&self.config) {
            self.log.push_str(&format!("Ошибка сохранения настроек: {}\n", e));
        } else {
            self.log.push_str("Настройки сохранены.\n");
        }
    }

    fn search(&mut self) {
        let q = self.search.trim().to_lowercase();

        if q.is_empty() {
            self.search_result = "Введите IP, DNS-имя или MAC".to_string();
            return;
        }

        let q_ip = q.parse::<std::net::IpAddr>().ok().or_else(|| discovery::resolve_domain_to_ip(&q));
        let q_mac = discovery::normalize_mac(&q);

        for d in &self.state.devices {
            if let Some(qip) = q_ip {
                if d.ip == Some(qip) {
                    self.search_result = format!(
                        "{}: IP={:?}, MAC={:?}, switch={}, port={:?}, online={}",
                        d.hostname, d.ip, d.mac, d.switch_ip.clone().unwrap_or_else(|| "не найдено".into()), d.switch_port, d.online
                    );
                    return;
                }
            }

            if d.hostname.to_lowercase() == q {
                self.search_result = format!(
                    "{}: IP={:?}, MAC={:?}, switch={}, port={:?}, online={}",
                    d.hostname, d.ip, d.mac, d.switch_ip.clone().unwrap_or_else(|| "не найдено".into()), d.switch_port, d.online
                );
                return;
            }

            if !q_mac.is_empty() && d.mac.as_ref().map(discovery::normalize_mac) == Some(q_mac.clone()) {
                self.search_result = format!(
                    "{}: IP={:?}, MAC={:?}, switch={}, port={:?}, online={}",
                    d.hostname, d.ip, d.mac, d.switch_ip.clone().unwrap_or_else(|| "не найдено".into()), d.switch_port, d.online
                );
                return;
            }
        }

        self.search_result = "Не найдено".to_string();
    }

    fn save_export(&mut self, kind: &str) {
        let res = match kind {
            "png" => export::png(&self.state, &self.config),
            "vdx" => export::visio(&self.state, &self.config),
            "csv" => export::csv(&self.state, &self.config),
            "json" => export::json(&self.state, &self.config),
            "svg" => export::svg(&self.state, &self.config),
            "dot" => export::dot(&self.state, &self.config),
            _ => Err("unknown format".into()),
        };

        match res {
            Ok(path) => {
                self.log.push_str(&format!("Сохранено: {}\n", path.display()));
            }
            Err(e) => {
                self.log.push_str(&format!("Ошибка экспорта {}: {}\n", kind, e));
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            let events = {
                let mut v = Vec::new();
                while let Ok(event) = rx.try_recv() {
                    v.push(event);
                }
                v
            };

            for event in events {
                self.apply_event(event);
            }

            if !events.is_empty() {
                ctx.request_repaint();
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.label(
                egui::RichText::new("LAN Mapper — production")
                    .strong()
                    .size(20.0),
            );

            ui.horizontal(|ui| {
                if ui.button(if self.scanning {
                    "Идёт сканирование..."
                } else {
                    "Scan"
                })
                .clicked()
                    && !self.scanning
                {
                    self.start_scan();
                }

                ui.separator();

                if ui.button("Search").clicked() {
                    self.search();
                }

                ui.separator();

                if ui.button("PNG").clicked() {
                    self.save_export("png");
                }

                if ui.button("VDX").clicked() {
                    self.save_export("vdx");
                }

                if ui.button("CSV").clicked() {
                    self.save_export("csv");
                }

                if ui.button("JSON").clicked() {
                    self.save_export("json");
                }

                if ui.button("SVG").clicked() {
                    self.save_export("svg");
                }

                if ui.button("DOT").clicked() {
                    self.save_export("dot");
                }

                ui.separator();

                if ui.button(if self.monitor_running() {
                    "Мониторинг: ON"
                } else {
                    "Мониторинг: OFF"
                })
                .clicked()
                {
                    if self.monitor_running() {
                        self.stop_monitor();
                    } else {
                        self.start_monitor();
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.label("Поиск IP / DNS / MAC:");
                ui.text_edit_singleline(&mut self.search);
            });

            ui.label(&self.search_result);

            ui.horizontal(|ui| {
                ui.label(format!("Прогресс: {}/{}", self.scan_done, self.scan_total));
                ui.label(format!("Устройств: {}", self.state.devices.len()));
                ui.label(format!("Связей: {}", self.state.edges.len()));
                ui.label(format!(
                    "Мониторинг: {}",
                    if self.monitor_running() {
                        "работает"
                    } else {
                        "остановлен"
                    }
                ));
            });

            ui.menu_button("Меню", |ui| {
                if ui.button("Расширенный режим").clicked() {
                    self.show_advanced = true;
                }
            });

            if self.show_advanced {
                ui.separator();
                ui.label("Расширенный режим");

                ui.horizontal(|ui| {
                    ui.label("Подсети / диапазоны:");
                    ui.text_edit_singleline(&mut self.advanced_ranges);
                });

                ui.horizontal(|ui| {
                    ui.label("SNMP community:");
                    ui.text_edit_singleline(&mut self.config.snmp_community);

                    ui.checkbox("Fallback probes", &mut self.config.fallback);
                    ui.checkbox("Nmap", &mut self.config.nmap);
                });

                ui.horizontal(|ui| {
                    ui.label("Потоки:");
                    ui.add(egui::DragValue::new(&mut self.config.concurrency).range(1..=256));

                    ui.label("Timeout ms:");
                    ui.add(egui::DragValue::new(&mut self.config.timeout_ms).range(50..=10000));

                    ui.label("PNG scale:");
                    ui.add(egui::DragValue::new(&mut self.config.png_scale).range(1..=4));
                });

                ui.horizontal(|ui| {
                    ui.label("Каталог экспорта:");
                    ui.text_edit_singleline(&mut self.config.export_dir);

                    ui.checkbox("История", &mut self.config.save_history);
                });

                ui.horizontal(|ui| {
                    ui.checkbox("Мониторинг", &mut self.config.monitoring);
                    ui.label("Интервал сек:");
                    ui.add(egui::DragValue::new(&mut self.config.monitor_interval_secs).range(5..=3600));
                });

                ui.horizontal(|ui| {
                    if ui.button("Сохранить настройки").clicked() {
                        self.save_settings();
                    }

                    if ui.button("Скрыть расширенный режим").clicked() {
                        self.show_advanced = false;
                    }
                });
            }

            ui.separator();
            ui.label("Устройства:");

            let mut table = egui::TableBuilder::new(ui)
                .striped(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::TOP));

            table.header(|mut h| {
                h.col("IP");
                h.col("MAC");
                h.col("Name");
                h.col("Kind");
                h.col("Online");
                h.col("Switch");
                h.col("Port");
                h.col("Services");
            });

            table.body(|mut b| {
                for d in &self.state.devices {
                    b.row(18.0, |mut r| {
                        r.col(|ui| ui.label(d.ip.map(|x| x.to_string()).unwrap_or_default()));
                        r.col(|ui| ui.label(d.mac.clone().unwrap_or_default()));
                        r.col(|ui| ui.label(&d.hostname));
                        r.col(|ui| {
                            let kind = match d.kind {
                                crate::model::DeviceKind::Unknown => "unknown",
                                crate::model::DeviceKind::Endpoint => "endpoint",
                                crate::model::DeviceKind::Switch => "switch",
                                crate::model::DeviceKind::Router => "router",
                            };
                            ui.label(kind);
                        });
                        r.col(|ui| ui.label(if d.online { "online" } else { "offline" }));
                        r.col(|ui| ui.label(d.switch_ip.clone().unwrap_or_default()));
                        r.col(|ui| ui.label(d.switch_port.clone().unwrap_or_default()));
                        r.col(|ui| ui.label(d.services.join(",")));
                    });
                }
            });

            ui.separator();
            ui.label("Лог:");

            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .max_height(180.0)
                .show(ui, |ui| {
                    ui.label(&self.log);
                });
        });
    }
}
