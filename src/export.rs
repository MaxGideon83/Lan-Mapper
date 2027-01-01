use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use image::{Rgba, RgbaImage};

use crate::config::Config;
use crate::model::{DeviceKind, MapState};

pub fn png(state: &MapState, cfg: &Config) -> Result<PathBuf, String> {
    let (coords, size) = layout(state);
    let (w, h) = size;

    let mut img = RgbaImage::new(w as u32, h as u32);

    for y in 0..h as u32 {
        for x in 0..w as u32 {
            img.put_pixel(x, y, Rgba([248, 250, 252, 255]));
        }
    }

    for e in &state.edges {
        if let (Some(a), Some(b)) = (coords.get(&e.from), coords.get(&e.to)) {
            draw_line(img, a.0 + 125, a.1 + 34, b.0 + 125, b.1 + 34, [150, 160, 170, 255], 3);
        }
    }

    let scale = (cfg.png_scale as i32).max(1);

    for d in &state.devices {
        if let Some((x, y)) = coords.get(&d.id()) {
            draw_rect(img, *x, *y, 250, 68, fill_color(d.kind));
            draw_rect(img, *x, *y, 250, 4, [35, 40, 45, 255]);

            let max1 = if scale >= 2 { 18 } else { 30 };
            let max2 = if scale >= 2 { 20 } else { 32 };

            let line1 = trunc(&d.hostname, max1);
            let line2 = if let Some(ip) = d.ip {
                ip.to_string()
            } else if let Some(mac) = &d.mac {
                mac.clone()
            } else {
                d.hostname.clone()
            };

            let text = text_color(d.kind);
            draw_text(img, *x + 8, *y + 8, &line1, text, scale);
            draw_text(img, *x + 8, *y + 34, &trunc(&line2, max2), text, scale);
        }
    }

    let path = export_path(cfg, "png")?;
    img.save(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn visio(state: &MapState, cfg: &Config) -> Result<PathBuf, String> {
    let (coords, _) = layout(state);

    let mut ids = BTreeMap::new();
    for (i, d) in state.devices.iter().enumerate() {
        ids.insert(d.id(), i as i32 + 1);
    }

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    xml.push_str(
        "<Document xmlns=\"http://schemas.microsoft.com/office/visio/2006/XML\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\n",
    );
    xml.push_str(" <DocumentProperties><Title>LAN map</Title></DocumentProperties>\n");
    xml.push_str(" <FaceNames><FaceName ID=\"0\" Name=\"Arial\"/></FaceNames>\n");
    xml.push_str(" <Styles><Style ID=\"0\" Name=\"No Style\"/></Styles>\n");
    xml.push_str(" <Masters/>\n");
    xml.push_str(" <Backgrounds/>\n");
    xml.push_str(" <Layers/>\n");
    xml.push_str(" <Shapes>\n");

    for (i, d) in state.devices.iter().enumerate() {
        let id = i as i32 + 1;
        let (x, y) = coords.get(&d.id()).copied().unwrap_or((100, 100));
        let pin_x = (x as f32 + 125.0) / 96.0;
        let pin_y = (y as f32 + 34.0) / 96.0;

        let ip = d.ip.map(|x| x.to_string()).unwrap_or_default();
        let mac = d.mac.clone().unwrap_or_default();
        let switch = d.switch_ip.clone().unwrap_or_default();
        let port = d.switch_port.clone().unwrap_or_default();

        let text = format!(
            "{}\nIP: {}\nMAC: {}\nSwitch: {}\nPort: {}\nOnline: {}",
            d.hostname, ip, mac, switch, port, d.online
        );

        xml.push_str(&format!(
            "  <Shape ID=\"{}\" Type=\"Shape\" NameU=\"node_{}\" Name=\"{}\">\n",
            id,
            id,
            xml_escape(&d.hostname)
        ));
        xml.push_str(&format!(
            "   <XForm><PinX>{:.6}</PinX><PinY>{:.6}</PinY><Width>2.6</Width><Height>0.75</Height></XForm>\n",
            pin_x, pin_y
        ));
        xml.push_str("   <Line><Color>0x404040</Color><Weight>1pt</Weight></Line>\n");
        xml.push_str(&format!(
            "   <Fill><Color>0x{:02X}{:02X}{:02X}</Color></Fill>\n",
            fill_color(d.kind)[0],
            fill_color(d.kind)[1],
            fill_color(d.kind)[2]
        ));
        xml.push_str(&format!("   <Text>{}</Text>\n", xml_escape(&text)));
        xml.push_str("  </Shape>\n");
    }

    for e in &state.edges {
        if let (Some(a), Some(b)) = (ids.get(&e.from), ids.get(&e.to)) {
            xml.push_str(&format!(
                "  <Connect FromSheet=\"{}\" FromCell=\"BeginX\" ToSheet=\"{}\" ToCell=\"EndX\"/>\n",
                a, b
            ));
        }
    }

    xml.push_str(" </Shapes>\n</Document>\n");

    let path = export_path(cfg, "vdx")?;
    std::fs::write(path, xml).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn csv(state: &MapState, cfg: &Config) -> Result<PathBuf, String> {
    let mut s = String::from("id,ip,mac,hostname,kind,online,switch_ip,switch_port,vlan,services,sources,last_seen\n");

    for d in &state.devices {
        let ip = d.ip.map(|x| x.to_string()).unwrap_or_default();
        let mac = d.mac.clone().unwrap_or_default();
        let switch_ip = d.switch_ip.clone().unwrap_or_default();
        let switch_port = d.switch_port.clone().unwrap_or_default();
        let vlan = d.vlan.clone().unwrap_or_default();
        let services = csv_escape(&d.services.join(";"));
        let sources = csv_escape(&d.sources.join(";"));

        s.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{}\n",
            csv_escape(&d.id()),
            csv_escape(&ip),
            csv_escape(&mac),
            csv_escape(&d.hostname),
            kind_name(d.kind),
            d.online,
            csv_escape(&switch_ip),
            csv_escape(&switch_port),
            csv_escape(&vlan),
            services,
            sources,
            csv_escape(&d.last_seen)
        ));
    }

    let path = export_path(cfg, "csv")?;
    std::fs::write(path, s).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn json(state: &MapState, cfg: &Config) -> Result<PathBuf, String> {
    let path = export_path(cfg, "json")?;
    let s = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(path, s).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn svg(state: &MapState, cfg: &Config) -> Result<PathBuf, String> {
    let (coords, size) = layout(state);
    let (w, h) = size;

    let mut s = String::new();
    s.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" style=\"background:#f8fafc\">",
        w, h
    ));

    for e in &state.edges {
        if let (Some(a), Some(b)) = (coords.get(&e.from), coords.get(&e.to)) {
            s.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#8a94a0\" stroke-width=\"2\"/>",
                a.0 + 125, a.1 + 34, b.0 + 125, b.1 + 34
            ));
            s.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-family=\"Arial\" font-size=\"12\" fill=\"#444\">{}</text>",
                (a.0 + b.0) / 2 + 125,
                (a.1 + b.1) / 2 + 20,
                xml_escape(&e.label)
            ));
        }
    }

    for d in &state.devices {
        if let Some((x, y)) = coords.get(&d.id()) {
            let c = fill_color(d.kind);
            let ip = d.ip.map(|x| x.to_string()).unwrap_or_default();
            let mac = d.mac.clone().unwrap_or_default();

            s.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"250\" height=\"68\" rx=\"8\" ry=\"8\" fill=\"#{:02x}{:02x}{:02x}\" stroke=\"#2c3138\"/>",
                x, y, c[0], c[1], c[2]
            ));
            s.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-family=\"Arial\" font-size=\"14\" fill=\"#111\">{}</text>",
                x + 10, y + 22, xml_escape(&trunc(&d.hostname, 24))
            ));
            s.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-family=\"Arial\" font-size=\"12\" fill=\"#333\">{} / {}</text>",
                x + 10, y + 44, ip, mac
            ));
        }
    }

    s.push_str("</svg>");

    let path = export_path(cfg, "svg")?;
    std::fs::write(path, s).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn dot(state: &MapState, cfg: &Config) -> Result<PathBuf, String> {
    let mut s = String::from("digraph lan {\n");
    s.push_str("  node [shape=box style=filled fillcolor=lightgray];\n");

    for d in &state.devices {
        let kind = kind_name(d.kind);
        let ip = d.ip.map(|x| x.to_string()).unwrap_or_default();
        let mac = d.mac.clone().unwrap_or_default();
        let label = format!("{}\\nIP: {}\\nMAC: {}\\n{}", d.hostname, ip, mac, kind);

        s.push_str(&format!("  \"{}\" [label=\"{}\"];\n", d.id(), dot_escape(&label)));
    }

    for e in &state.edges {
        s.push_str(&format!("  \"{}\" -> \"{}\" [label=\"{}\"];\n", e.from, e.to, dot_escape(&e.label)));
    }

    s.push_str("}\n");

    let path = export_path(cfg, "dot")?;
    std::fs::write(path, s).map_err(|e| e.to_string())?;
    Ok(path)
}

fn export_path(cfg: &Config, ext: &str) -> Result<PathBuf, String> {
    let dir = PathBuf::from(&cfg.export_dir);
    if !dir.as_os_str().is_empty() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| format!("{}{:03}", d.as_secs(), d.subsec_millis()))
        .unwrap_or_else(|_| "0".into());

    Ok(dir.join(format!("lan-mapper-{}.{}", ts, ext)))
}

fn layout(state: &MapState) -> (BTreeMap<String, (i32, i32)>, (i32, i32)) {
    let mut coords = BTreeMap::new();
    let mut sw = 0usize;
    let mut dev = 0usize;

    for d in &state.devices {
        let id = d.id();
        let (x, y) = if matches!(d.kind, DeviceKind::Switch | DeviceKind::Router) {
            (100, 100 + sw as i32 * 100)
        } else {
            (420 + (dev % 3) as i32 * 300, 100 + (dev / 3) as i32 * 100)
        };

        coords.insert(id, (x, y));

        if matches!(d.kind, DeviceKind::Switch | DeviceKind::Router) {
            sw += 1;
        } else {
            dev += 1;
        }
    }

    let mut max_x = 900;
    let mut max_y = 600;

    for (x, y) in coords.values() {
        max_x = max_x.max(*x + 300);
        max_y = max_y.max(*y + 120);
    }

    (coords, (max_x, max_y))
}

fn fill_color(kind: DeviceKind) -> [u8; 4] {
    match kind {
        DeviceKind::Switch => [90, 140, 220, 255],
        DeviceKind::Router => [255, 160, 70, 255],
        DeviceKind::Endpoint => [190, 195, 200, 255],
        DeviceKind::Unknown => [210, 215, 220, 255],
    }
}

fn text_color(kind: DeviceKind) -> [u8; 4] {
    match kind {
        DeviceKind::Switch => [255, 255, 255, 255],
        _ => [20, 25, 30, 255],
    }
}

fn kind_name(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Unknown => "unknown",
        DeviceKind::Endpoint => "endpoint",
        DeviceKind::Switch => "switch",
        DeviceKind::Router => "router",
    }
}

fn trunc(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        return s.to_string();
    }

    let take = max.saturating_sub(2);
    let mut out: String = chars.iter().take(take).collect();
    out.push_str("..");
    out
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn dot_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn draw_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, color: [u8; 4]) {
    let (width, height) = (img.width() as i32, img.height() as i32);

    for yy in y..y + h {
        for xx in x..x + w {
            if xx >= 0 && yy >= 0 && xx < width && yy < height {
                img.put_pixel(xx as u32, yy as u32, Rgba(color));
            }
        }
    }
}

fn draw_line(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
    thickness: i32,
) {
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let steps = dx.max(dy).max(1);

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = (x0 as f32 + (x1 as f32 - x0 as f32) * t).round() as i32;
        let y = (y0 as f32 + (y1 as f32 - y0 as f32) * t).round() as i32;
        draw_rect(img, x - thickness / 2, y - thickness / 2, thickness, thickness, color);
    }
}

fn draw_text(
    img: &mut RgbaImage,
    x: i32,
    y: i32,
    text: &str,
    color: [u8; 4],
    scale: i32,
) {
    let scale = scale.max(1);
    let mut cx = x;

    for ch in text.chars() {
        let glyph = font5x7(ch.to_ascii_uppercase());

        for (r, row) in glyph.iter().enumerate() {
            for c in 0..5 {
                if row & (1 << (4 - c)) != 0 {
                    draw_rect(img, cx + c * scale, y + r * scale, scale, scale, color);
                }
            }
        }

        cx += 6 * scale;
    }
}

fn font5x7(c: char) -> [u8; 7] {
    match c {
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 6, 8, 16, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [28, 18, 17, 17, 17, 18, 28],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        ' ' => [0; 7],
        '.' => [0, 0, 0, 0, 0, 4, 4],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '-' => [0, 0, 0, 14, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '[' => [14, 8, 8, 8, 8, 8, 14],
        ']' => [14, 2, 2, 2, 2, 2, 14],
        ',' => [0, 0, 0, 4, 8, 0, 8],
        '+' => [0, 4, 4, 14, 4, 4, 0],
        '=' => [0, 0, 14, 0, 14, 0, 0],
        '?' => [14, 17, 1, 2, 4, 0, 4],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        _ => [0; 7],
    }
}
