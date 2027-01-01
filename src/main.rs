mod app;
mod config;
mod discovery;
mod export;
mod model;
mod monitor;
mod scanner;
mod storage;

fn main() {
    let log_path = std::env::current_dir()
        .ok()
        .map(|d| d.join("lan_mapper.log"))
        .unwrap_or_else(|_| std::path::PathBuf::from("lan_mapper.log"));

    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        tracing_subscriber::fmt()
            .with_writer(file)
            .with_ansi(false)
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_ansi(false)
            .init();
    }

    let options = eframe::NativeOptions::default();

    let _ = eframe::run_native(
        "LAN Mapper",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    );
}
