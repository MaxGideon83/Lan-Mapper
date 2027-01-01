use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use regex::Regex;

use crate::config::Config;
use crate::model::{Device, DeviceKind, now_iso};

pub fn probe(ip: IpAddr, cfg: &Config) -> Option<Device> {
    if !is_alive(ip, cfg) {
        return None;
    }

    let ip_str = ip.to_string();
    let timeout = Duration::from_millis(cfg.timeout_ms.max(100));

    let mac = get_arp_mac(&ip_str);
    let sysdescr = snmp_get(
        &ip_str,
        &cfg.snmp_community,
        "1.3.6.1.2.1.1.1.0",
        timeout,
    );

    let kind = classify(&sysdescr);

    let hostname = reverse_dns(&ip_str)
        .or_else(|| {
            sysdescr.as_deref().map(|s| {
                s.split_whitespace()
                    .next()
                    .unwrap_or(s)
                    .chars()
                    .take(32)
                    .collect::<String>()
            })
        })
        .unwrap_or(ip_str.clone());

    let mut services = Vec::new();
    let mut sources = Vec::new();

    if mac.is_some() {
        sources.push("arp".into());
    }

    if sysdescr.is_some() {
        sources.push("snmp".into());
    }

    if cfg.fallback {
        services = tcp_services(ip, timeout);
        sources.push("tcp".into());

        if services.iter().any(|s| s == "ssh:22") {
            if let Some(banner) = ssh_banner(ip, timeout) {
                services.push(format!("ssh-banner: {}", banner));
            }
        }

        if let Some(port) = services.iter().find_map(|s| {
            if s.starts_with("http:") {
                s.split_once(':').and_then(|(_, p)| p.parse::<u16>().ok())
            } else {
                None
            }
        }) {
            if let Some(title) = http_title(ip, port, timeout) {
                services.push(format!("http-title: {}", title));
            }
        }

        if cfg.nmap {
            if let Some(nmap_line) = nmap_probe(&ip_str) {
                services.push(nmap_line);
                sources.push("nmap".into());
            }
        }
    }

    Some(Device {
        ip: Some(ip),
        mac,
        hostname,
        kind,
        online: true,
        switch_ip: None,
        switch_port: None,
        vlan: None,
        services,
        sources,
        last_seen: now_iso(),
    })
}

pub fn is_alive(ip: IpAddr, cfg: &Config) -> bool {
    let ip_str = ip.to_string();

    if ping_system(&ip_str, cfg.timeout_ms) {
        return true;
    }

    let timeout = Duration::from_millis(cfg.timeout_ms.max(100));

    for port in [135u16, 445, 80, 443] {
        if tcp_open(ip, port, timeout) {
            return true;
        }
    }

    snmp_get(
        &ip_str,
        &cfg.snmp_community,
        "1.3.6.1.2.1.1.1.0",
        timeout,
    )
    .is_some()
}

pub fn map_switch(switch_ip: &str, cfg: &Config) -> Vec<(String, String)> {
    let timeout = Duration::from_millis(cfg.timeout_ms.max(100));
    let if_names = get_if_names(switch_ip, &cfg.snmp_community, timeout);

    let mut out = Vec::new();

    for (oid, _mac) in snmp_walk(
        switch_ip,
        &cfg.snmp_community,
        "1.3.6.1.2.1.4.22.1.3",
        timeout,
        500,
    ) {
        if let Some((if_index, ip)) =
            parse_ip_table_oid(&oid, "1.3.6.1.2.1.4.22.1.3")
        {
            let port = if_names
                .get(&if_index)
                .cloned()
                .unwrap_or_else(|| format!("if{}", if_index));

            out.push((ip, port));
        }
    }

    out
}

pub fn resolve_domain_to_ip(name: &str) -> Option<IpAddr> {
    (name.to_string(), 0u16)
        .to_socket_addrs()
        .ok()?
        .next()
        .map(|a| a.ip())
}

pub fn normalize_mac(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn classify(sysdescr: &Option<String>) -> DeviceKind {
    if let Some(s) = sysdescr {
        let l = s.to_lowercase();

        if l.contains("router") || l.contains("gateway") {
            return DeviceKind::Router;
        }

        if is_network_device(&l) {
            return DeviceKind::Switch;
        }
    }

    DeviceKind::Unknown
}

fn is_network_device(s: &str) -> bool {
    [
        "switch", "router", "firewall", "gateway", "cisco", "juniper",
        "mikrotik", "huawei", "h3c", "hp", "aruba", "netgear", "tp-link",
        "linksys", "avaya", "foundry",
    ]
    .iter()
    .any(|k| s.contains(k))
}

fn ping_system(ip: &str, timeout_ms: u32) -> bool {
    let t = timeout_ms.to_string();

    if cfg!(windows) {
        if let Ok(out) = Command::new("ping")
            .args(["-n", "1", "-w", t.as_str(), ip])
            .output()
        {
            return out.status.success();
        }
    } else {
        if let Ok(out) = Command::new("ping").args(["-c", "1", "-W", "1", ip]).output() {
            return out.status.success();
        }
    }

    false
}

fn tcp_open(ip: IpAddr, port: u16, timeout: Duration) -> bool {
    TcpStream::connect_timeout(&SocketAddr::new(ip, port), timeout).is_ok()
}

fn tcp_services(ip: IpAddr, timeout: Duration) -> Vec<String> {
    let mut out = Vec::new();

    let candidates: [(u16, &str); 11] = [
        (22, "ssh"),
        (80, "http"),
        (443, "https"),
        (445, "smb"),
        (3389, "rdp"),
        (8080, "http"),
        (8443, "https"),
        (5000, "https"),
        (8000, "http"),
        (9100, "print"),
        (623, "ipmi"),
    ];

    for (port, name) in candidates.iter() {
        if tcp_open(ip, *port, timeout) {
            out.push(format!("{}:{}", name, port));
        }
    }

    out
}

fn ssh_banner(ip: IpAddr, timeout: Duration) -> Option<String> {
    let mut stream = TcpStream::connect_timeout(&SocketAddr::new(ip, 22), timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;

    let mut buf = [0u8; 128];
    let n = stream.read(&mut buf).ok()?;

    let s = String::from_utf8_lossy(&buf[..n]).to_string();
    let line = s.lines().next()?;
    let banner = line.chars().take(80).collect::<String>();

    if banner.is_empty() {
        None
    } else {
        Some(banner)
    }
}

fn http_title(ip: IpAddr, port: u16, timeout: Duration) -> Option<String> {
    let mut stream = TcpStream::connect_timeout(&SocketAddr::new(ip, port), timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;

    let req = format!(
        "GET / HTTP/1.0\r\nHost: test\r\nUser-Agent: lan-mapper\r\nConnection: close\r\n\r\n"
    );

    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];

    for _ in 0..4 {
        let n = match stream.read(&mut tmp) {
            Ok(n) => n,
            Err(_) => break,
        };

        if n == 0 {
            break;
        }

        buf.extend_from_slice(&tmp[..n]);

        if buf.len() > 16384 {
            break;
        }
    }

    let s = String::from_utf8_lossy(&buf).to_string();

    let body_start = s.find("\r\n\r\n")? + 4;
    let body = &s[body_start..];

    let re = Regex::new(r"(?i)<title[^>]*>(.*?)</title>").ok()?;

    if let Some(caps) = re.captures(body) {
        if let Some(title) = caps.get(1) {
            let t = title.as_str().chars().take(48).collect::<String>();
            if !t.is_empty() {
                return Some(t);
            }
        }
    }

    None
}

fn reverse_dns(ip: &str) -> Option<String> {
    if let Some(v) = reverse_with("host", &["-t", "PTR", ip]) {
        return Some(v);
    }

    if let Some(v) = reverse_with("dig", &["-x", ip]) {
        return Some(v);
    }

    if let Some(v) = reverse_with("nslookup", &["-q=ptr", ip]) {
        return Some(v);
    }

    None
}

fn reverse_with(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;

    if !out.status.success() {
        return None;
    }

    let s = String::from_utf8_lossy(&out.stdout).to_string();

    for line in s.lines() {
        if let Some(v) = line.split(" is an alias for ").nth(1) {
            return Some(clean_dns(v));
        }

        if let Some(v) = line.split(" has address: ").nth(1) {
            return Some(clean_dns(v));
        }

        if let Some(v) = line.split("Name:").nth(1) {
            return Some(clean_dns(v));
        }
    }

    None
}

fn clean_dns(v: &str) -> String {
    v.trim().trim_end_matches('.').to_string()
}

fn nmap_probe(ip: &str) -> Option<String> {
    let mut child = Command::new("nmap")
        .args([
            "-Pn",
            "-sT",
            "-p",
            "22,80,443,445,3389,8080,8443,5000,8000,9100,623",
            "--open",
            "-T4",
            "--reason",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(ip.as_bytes());
        let _ = stdin.flush();
    }

    let out = child.wait_with_output().ok()?;

    if !out.status.success() {
        return None;
    }

    let s = String::from_utf8_lossy(&out.stdout).to_string();

    s.lines()
        .rev()
        .find(|l| l.contains(ip))
        .map(|l| l.chars().take(180).collect())
}

fn get_arp_mac(ip: &str) -> Option<String> {
    parse_arp_table().get(ip).cloned()
}

fn parse_arp_table() -> HashMap<String, String> {
    let out = match Command::new("arp").arg("-a").output() {
        Ok(out) => out,
        Err(_) => return HashMap::new(),
    };

    let s = String::from_utf8_lossy(&out.stdout).to_string();

    let re = match Regex::new(
        r"(\d{1,3}(?:\.\d{1,3}){3})\s+(?:\(.*?\)\s+)?(?:at\s+)?([0-9A-Fa-f]{2}(?::|-)[0-9A-Fa-f]{2}(?::|-)[0-9A-Fa-f]{2}(?::|-)[0-9A-Fa-f]{2}(?::|-)[0-9A-Fa-f]{2}(?::|-)[0-9A-Fa-f]{2})",
    ) {
        Ok(re) => re,
        Err(_) => return HashMap::new(),
    };

    let mut map = HashMap::new();

    for caps in re.captures_iter(&s) {
        if let (Some(ip), Some(mac)) = (caps.get(1), caps.get(2)) {
            map.insert(
                ip.as_str().to_string(),
                mac.as_str()
                    .replace('-', ":")
                    .to_lowercase(),
            );
        }
    }

    map
}

fn get_if_names(host: &str, community: &str, timeout: Duration) -> HashMap<String, String> {
    let mut map = HashMap::new();

    for (oid, val) in snmp_walk(host, community, "1.3.6.1.2.1.31.1.1.1.1", timeout, 500) {
        if let Some(idx) = last_oid_part(&oid) {
            map.insert(idx, val);
        }
    }

    if map.is_empty() {
        for (oid, val) in snmp_walk(host, community, "1.3.6.1.2.1.2.2.1.2", timeout, 500) {
            if let Some(idx) = last_oid_part(&oid) {
                map.insert(idx, val);
            }
        }
    }

    map
}

fn last_oid_part(oid: &str) -> Option<String> {
    oid.rsplit('.').next().map(|s| s.to_string())
}

fn parse_ip_table_oid(oid: &str, base: &str) -> Option<(String, String)> {
    let rest = oid.strip_prefix(base)?.trim_start_matches('.');
    let parts: Vec<&str> = rest.split('.').collect();

    if parts.len() != 5 {
        return None;
    }

    let if_index = parts[0].to_string();
    let ip = format!("{}.{}.{}.{}", parts[1], parts[2], parts[3], parts[4]);

    Some((if_index, ip))
}

// ---------------------------------------------------------------------------
// SNMP v2c client
// ---------------------------------------------------------------------------

static SNMP_REQ_ID: AtomicU32 = AtomicU32::new(1);

fn host_to_addr(host: &str) -> Option<SocketAddr> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(SocketAddr::new(ip, 161));
    }

    (host.to_string(), 161u16).to_socket_addrs().ok()?.next()
}

fn snmp_get(host: &str, community: &str, oid: &str, timeout: Duration) -> Option<String> {
    let addr = host_to_addr(host)?;
    let res = snmp_request(addr, community, 0, &[oid.to_string()], timeout)?;
    res.into_iter().next().map(|(_, v)| v)
}

fn snmp_getnext(
    host: &str,
    community: &str,
    oid: &str,
    timeout: Duration,
) -> Option<(String, String)> {
    let addr = host_to_addr(host)?;
    let res = snmp_request(addr, community, 1, &[oid.to_string()], timeout)?;
    res.into_iter().next()
}

fn snmp_walk(
    host: &str,
    community: &str,
    base: &str,
    timeout: Duration,
    max: usize,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut next = base.to_string();

    for _ in 0..max {
        let Some((oid, value)) = snmp_getnext(host, community, &next, timeout) else {
            break;
        };

        if !oid.starts_with(base) {
            break;
        }

        out.push((oid, value));
        next = oid;
    }

    out
}

fn snmp_request(
    addr: SocketAddr,
    community: &str,
    pdu_type: u8,
    oids: &[String],
    timeout: Duration,
) -> Option<Vec<(String, String)>> {
    let req_id = SNMP_REQ_ID.fetch_add(1, Ordering::SeqCst);

    let mut pdu = Vec::new();
    pdu.push(pdu_type);
    pdu.extend(encode_int(req_id));
    pdu.extend(encode_int(0));
    pdu.extend(encode_int(0));

    let mut vbs = Vec::new();
    for oid in oids {
        vbs.extend(encode_oid(oid));
        vbs.extend(encode_tlv(0x05, &[]));
    }

    pdu.extend(encode_tlv(0x30, &vbs));

    let mut pkt = encode_int(1);
    pkt.extend(encode_string(community));
    pkt.extend(pdu);

    let bind_addr = if addr.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };

    let sock = UdpSocket::bind(bind_addr).ok()?;
    sock.connect(addr).ok()?;
    sock.set_read_timeout(Some(timeout)).ok()?;
    sock.set_write_timeout(Some(timeout)).ok()?;

    sock.send(&pkt).ok()?;

    let mut buf = [0u8; 4096];
    let n = sock.recv(&mut buf).ok()?;

    parse_response(&buf[..n])
}

fn encode_int(v: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut n = v;

    while n > 0 {
        out.push((n & 0xff) as u8);
        n >>= 8;
    }

    if out.is_empty() {
        out.push(0);
    }

    out.reverse();

    if out[0] & 0x80 != 0 {
        out.insert(0, 0);
    }

    encode_tlv(0x02, &out)
}

fn encode_string(s: &str) -> Vec<u8> {
    encode_tlv(0x04, s.as_bytes())
}

fn encode_tlv(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend(ber_len(payload.len()));
    out.extend(payload);
    out
}

fn ber_len(n: usize) -> Vec<u8> {
    if n < 128 {
        vec![n as u8]
    } else {
        let mut bytes = Vec::new();
        let mut x = n;

        while x > 0 {
            bytes.push((x & 0xff) as u8);
            x >>= 8;
        }

        bytes.reverse();
        let mut out = vec![0x80 | bytes.len() as u8];
        out.extend(bytes);
        out
    }
}

fn encode_oid(oid: &str) -> Vec<u8> {
    let parts: Vec<u32> = oid.split('.').filter_map(|p| p.parse().ok()).collect();

    let mut body = Vec::new();

    if parts.len() >= 2 {
        let first = parts[0].saturating_mul(40).saturating_add(parts[1]);
        body.extend(base128(first));
    } else if let Some(p) = parts.first() {
        body.extend(base128(*p));
    }

    for p in parts.iter().skip(2) {
        body.extend(base128(*p));
    }

    encode_tlv(0x06, &body)
}

fn base128(mut v: u32) -> Vec<u8> {
    let mut stack = Vec::new();
    stack.push((v & 0x7f) as u8);
    v >>= 7;

    while v > 0 {
        stack.push((0x80 | (v & 0x7f)) as u8);
        v >>= 7;
    }

    stack.reverse();
    stack
}

fn tlv_len(data: &[u8], pos: usize) -> Option<(usize, usize)> {
    if pos >= data.len() {
        return None;
    }

    let l = data[pos];

    if l < 0x80 {
        return Some((l as usize, pos + 1));
    }

    let count = (l & 0x7f) as usize;
    if count > 4 {
        return None;
    }

    if pos + 1 + count > data.len() {
        return None;
    }

    let mut len = 0usize;
    for i in 0..count {
        let b = data[pos + 1 + i] as usize;
        len = len.checked_shl(8).and_then(|x| x.checked_add(b))?;
    }

    Some((len, pos + 1 + count))
}

fn read_tlv(data: &[u8], pos: usize) -> Option<(u8, usize, usize, usize)> {
    if pos >= data.len() {
        return None;
    }

    let tag = data[pos];
    let (len, value_start) = tlv_len(data, pos + 1)?;
    let next = value_start.checked_add(len)?;

    Some((tag, value_start, len, next))
}

fn parse_response(data: &[u8]) -> Option<Vec<(String, String)>> {
    let (tag, seq_start, _, _) = read_tlv(data, 0)?;
    if tag != 0x30 {
        return None;
    }

    let mut p = seq_start;

    let (_, _, _, p) = read_tlv(data, p)?;
    let (_, _, _, p) = read_tlv(data, p)?;

    let pdu_type = *data.get(p)?;
    p += 1;

    if pdu_type != 0x02 {
        return None;
    }

    let (_, _, _, p) = read_tlv(data, p)?;
    let (_, _, _, p) = read_tlv(data, p)?;
    let (_, _, _, p) = read_tlv(data, p)?;

    let (vb_tag, vb_start, _, vb_end) = read_tlv(data, p)?;
    if vb_tag != 0x30 {
        return None;
    }

    let mut q = vb_start;
    let mut out = Vec::new();

    while q < vb_end {
        let (oid_tag, oid_start, oid_len, oid_end) = read_tlv(data, q)?;
        if oid_tag != 0x06 {
            return None;
        }

        let oid = decode_oid(&data[oid_start..oid_start + oid_len]).ok()?;

        let (val_tag, val_start, val_len, val_end) = read_tlv(data, oid_end)?;
        let value = decode_value(val_tag, &data[val_start..val_start + val_len]);

        out.push((oid, value));
        q = val_end;
    }

    Some(out)
}

fn decode_oid(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }

    let mut parts = Vec::new();
    let mut i = 0;
    let mut first = 0u64;

    while i < bytes.len() && bytes[i] & 0x80 != 0 {
        first = (first << 7) | (bytes[i] & 0x7f) as u64;
        i += 1;
    }

    if i < bytes.len() {
        first = (first << 7) | (bytes[i] & 0x7f) as u64;
        i += 1;
    }

    if first >= 40 {
        parts.push((first / 40) as u32);
        parts.push((first % 40) as u32);
    } else {
        parts.push(first as u32);
    }

    while i < bytes.len() {
        let mut v = 0u64;

        while i < bytes.len() {
            let b = bytes[i];
            i += 1;
            v = (v << 7) | (b & 0x7f) as u64;

            if b & 0x80 == 0 {
                break;
            }
        }

        parts.push(v as u32);
    }

    Some(
        parts
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join("."),
    )
}

fn decode_value(tag: u8, data: &[u8]) -> String {
    match tag {
        0x02 => {
            let mut v = 0u32;
            for b in data.iter().take(4).rev() {
                v = (v << 8) | *b as u32;
            }
            v.to_string()
        }
        0x04 => {
            if data.len() == 6 {
                format!(
                    "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                    data[0], data[1], data[2], data[3], data[4], data[5]
                )
            } else {
                String::from_utf8_lossy(data).to_string()
            }
        }
        0x05 => "NULL".into(),
        0x06 => decode_oid(data).unwrap_or_default(),
        0x41 => {
            let mut v = 0u32;
            for b in data.iter().take(4).rev() {
                v = (v << 8) | *b as u32;
            }
            v.to_string()
        }
        _ => data
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>(),
    }
}
