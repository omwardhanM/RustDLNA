use crate::dlna::net::{LanInterface, pick_ip_for_peer};
use crate::state::Telemetry;
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::watch;

const SSDP_PORT: u16 = 1900;
const SSDP_ADDR: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const MAX_AGE_SECS: u32 = 1800;

#[cfg(target_os = "windows")]
const SERVER_TOKEN: &str = concat!("Windows/10.0 UPnP/1.0 RustDLNA/", env!("CARGO_PKG_VERSION"));
#[cfg(target_os = "macos")]
const SERVER_TOKEN: &str = concat!("macOS/14.0 UPnP/1.0 RustDLNA/", env!("CARGO_PKG_VERSION"));
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const SERVER_TOKEN: &str = concat!("Linux/1.0 UPnP/1.0 RustDLNA/", env!("CARGO_PKG_VERSION"));

#[derive(Clone)]
pub struct SsdpConfig {
    pub server_uuid: String,
    pub http_port: u16,
    pub interfaces: Vec<LanInterface>,
}

pub async fn run_ssdp(
    cfg: SsdpConfig,
    telemetry: Arc<Telemetry>,
    mut shutdown: watch::Receiver<bool>,
) {
    if cfg.interfaces.is_empty() {
        telemetry.log("SSDP: no active LAN IPv4 interfaces found; discovery paused.");
        let _ = shutdown.wait_for(|v| *v).await;
        return;
    }

    let listener = match bind_multicast_socket(&cfg.interfaces) {
        Ok(sock) => Some(sock),
        Err(err) => {
            telemetry.log(format!(
                "SSDP warning: could not bind UDP :1900 ({err}); sending announcements only."
            ));
            None
        }
    };

    // Per-interface outbound sockets ensure multicast NOTIFY goes out on each selected NIC
    // and can be reused for unicast M-SEARCH responses.
    let senders = Arc::new(build_outbound_sockets(&cfg.interfaces));

    // Initial SSDP alive burst (sent twice per UPnP recommendation)
    send_notify_all(&senders, &cfg, "ssdp:alive").await;
    let early_stop = tokio::select! {
        _ = tokio::time::sleep(Duration::from_millis(250)) => false,
        _ = shutdown.wait_for(|v| *v) => true,
    };
    if early_stop {
        send_notify_all(&senders, &cfg, "ssdp:byebye").await;
        telemetry.log("SSDP sent ssdp:byebye and stopped.");
        return;
    }
    send_notify_all(&senders, &cfg, "ssdp:alive").await;
    telemetry.log(format!(
        "SSDP announcing on {}",
        cfg.interfaces
            .iter()
            .map(|i| format!("{} ({})", i.ip, i.name))
            .collect::<Vec<_>>()
            .join(", ")
    ));

    let mut announce_interval = tokio::time::interval(Duration::from_secs(300));
    announce_interval.tick().await; // consume immediate first tick

    let mut buf = vec![0u8; 4096];

    loop {
        tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    break;
                }
            }
            _ = announce_interval.tick() => {
                send_notify_all(&senders, &cfg, "ssdp:alive").await;
            }
            recv = async {
                match listener.as_ref() {
                    Some(sock) => sock.recv_from(&mut buf).await,
                    None => std::future::pending().await,
                }
            } => {
                if let Ok((len, peer)) = recv
                    && let Ok(text) = std::str::from_utf8(&buf[..len])
                    && let Some(req) = parse_msearch(text)
                {
                    let cfg_clone = cfg.clone();
                    let tel_clone = telemetry.clone();
                    let senders_clone = senders.clone();
                    tokio::spawn(async move {
                        respond_msearch(&senders_clone, &cfg_clone, &tel_clone, peer, req).await;
                    });
                }
            }
        }
    }

    send_notify_all(&senders, &cfg, "ssdp:byebye").await;
    telemetry.log("SSDP sent ssdp:byebye and stopped.");
}

fn bind_multicast_socket(interfaces: &[LanInterface]) -> std::io::Result<UdpSocket> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    sock.set_reuse_address(true)?;
    #[cfg(unix)]
    sock.set_reuse_port(true)?;
    sock.set_nonblocking(true)?;

    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, SSDP_PORT);
    sock.bind(&bind_addr.into())?;

    for iface in interfaces {
        let _ = sock.join_multicast_v4(&SSDP_ADDR, &iface.ip);
    }

    let std_udp: std::net::UdpSocket = sock.into();
    UdpSocket::from_std(std_udp)
}

fn build_outbound_sockets(interfaces: &[LanInterface]) -> Vec<(Ipv4Addr, UdpSocket)> {
    let mut out = Vec::new();
    for iface in interfaces {
        let Ok(sock) = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) else {
            continue;
        };
        let _ = sock.set_nonblocking(true);
        let _ = sock.set_multicast_ttl_v4(4);
        let _ = sock.set_multicast_if_v4(&iface.ip);
        if sock.bind(&SocketAddrV4::new(iface.ip, 0).into()).is_ok()
            && let Ok(udp) = UdpSocket::from_std(sock.into())
        {
            out.push((iface.ip, udp));
        }
    }
    out
}

fn notification_targets(uuid: &str) -> Vec<(String, String)> {
    vec![
        (
            "upnp:rootdevice".to_string(),
            format!("uuid:{uuid}::upnp:rootdevice"),
        ),
        (format!("uuid:{uuid}"), format!("uuid:{uuid}")),
        (
            "urn:schemas-upnp-org:device:MediaServer:1".to_string(),
            format!("uuid:{uuid}::urn:schemas-upnp-org:device:MediaServer:1"),
        ),
        (
            "urn:schemas-upnp-org:service:ContentDirectory:1".to_string(),
            format!("uuid:{uuid}::urn:schemas-upnp-org:service:ContentDirectory:1"),
        ),
        (
            "urn:schemas-upnp-org:service:ConnectionManager:1".to_string(),
            format!("uuid:{uuid}::urn:schemas-upnp-org:service:ConnectionManager:1"),
        ),
    ]
}

async fn send_notify_all(senders: &[(Ipv4Addr, UdpSocket)], cfg: &SsdpConfig, nts: &str) {
    let target = SocketAddr::V4(SocketAddrV4::new(SSDP_ADDR, SSDP_PORT));
    let targets = notification_targets(&cfg.server_uuid);

    for (ip, sock) in senders {
        let location = format!("http://{ip}:{}/device.xml", cfg.http_port);
        for (nt, usn) in &targets {
            let packet = if nts == "ssdp:alive" {
                format!(
                    "NOTIFY * HTTP/1.1\r\n\
                     HOST: 239.255.255.250:1900\r\n\
                     CACHE-CONTROL: max-age={MAX_AGE_SECS}\r\n\
                     LOCATION: {location}\r\n\
                     NT: {nt}\r\n\
                     NTS: ssdp:alive\r\n\
                     SERVER: {SERVER_TOKEN}\r\n\
                     USN: {usn}\r\n\r\n"
                )
            } else {
                format!(
                    "NOTIFY * HTTP/1.1\r\n\
                     HOST: 239.255.255.250:1900\r\n\
                     NT: {nt}\r\n\
                     NTS: ssdp:byebye\r\n\
                     USN: {usn}\r\n\r\n"
                )
            };
            let _ = sock.send_to(packet.as_bytes(), target).await;
        }
    }
}

struct MSearchRequest {
    st: String,
    mx_secs: u64,
}

fn parse_msearch(raw: &str) -> Option<MSearchRequest> {
    let mut lines = raw.lines();
    let first = lines.next()?.trim();
    if !first.to_ascii_uppercase().starts_with("M-SEARCH ") {
        return None;
    }

    let mut st = None;
    let mut mx = 1u64;
    let mut man_discover = false;

    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_uppercase();
            let val = v.trim();
            match key.as_str() {
                "ST" => st = Some(val.to_string()),
                "MX" => {
                    if let Ok(parsed) = val.parse::<u64>() {
                        mx = parsed.clamp(0, 5);
                    }
                }
                "MAN" if val.contains("ssdp:discover") => {
                    man_discover = true;
                }
                _ => {}
            }
        }
    }

    if !man_discover {
        return None;
    }
    Some(MSearchRequest {
        st: st?,
        mx_secs: mx,
    })
}

async fn respond_msearch(
    senders: &[(Ipv4Addr, UdpSocket)],
    cfg: &SsdpConfig,
    telemetry: &Telemetry,
    peer: SocketAddr,
    req: MSearchRequest,
) {
    let targets = notification_targets(&cfg.server_uuid);
    let matched: Vec<(String, String)> = if req.st.eq_ignore_ascii_case("ssdp:all") {
        targets
    } else {
        targets
            .into_iter()
            .filter(|(nt, _)| nt.eq_ignore_ascii_case(&req.st))
            .collect()
    };

    if matched.is_empty() {
        return;
    }

    // Small randomized jitter within MX window (capped to keep discovery snappy)
    if req.mx_secs > 0 {
        let jitter_ms = (peer.port() as u64 * 37) % (req.mx_secs.min(2) * 350 + 50);
        tokio::time::sleep(Duration::from_millis(jitter_ms)).await;
    }

    let chosen_ip = pick_ip_for_peer(peer.ip(), &cfg.interfaces).unwrap_or(cfg.interfaces[0].ip);
    let location = format!("http://{chosen_ip}:{}/device.xml", cfg.http_port);

    let ephemeral_sock;
    let sock = if let Some((_, existing)) = senders.iter().find(|(ip, _)| *ip == chosen_ip) {
        existing
    } else {
        let Ok(bound) = UdpSocket::bind(SocketAddrV4::new(chosen_ip, 0)).await else {
            return;
        };
        ephemeral_sock = bound;
        &ephemeral_sock
    };

    for (st, usn) in matched {
        let resp = format!(
            "HTTP/1.1 200 OK\r\n\
             CACHE-CONTROL: max-age={MAX_AGE_SECS}\r\n\
             EXT:\r\n\
             LOCATION: {location}\r\n\
             SERVER: {SERVER_TOKEN}\r\n\
             ST: {st}\r\n\
             USN: {usn}\r\n\r\n"
        );
        let _ = sock.send_to(resp.as_bytes(), peer).await;
    }

    if req.st.eq_ignore_ascii_case("ssdp:all")
        || req.st.contains("MediaServer")
        || req.st.contains("ContentDirectory")
    {
        telemetry.log(format!(
            "SSDP discovery reply -> {} (ST: {})",
            peer.ip(),
            req.st
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_msearch_packet() {
        let pkt = "M-SEARCH * HTTP/1.1\r\n\
                   HOST: 239.255.255.250:1900\r\n\
                   MAN: \"ssdp:discover\"\r\n\
                   MX: 2\r\n\
                   ST: urn:schemas-upnp-org:device:MediaServer:1\r\n\r\n";
        let req = parse_msearch(pkt).expect("should parse M-SEARCH");
        assert_eq!(req.st, "urn:schemas-upnp-org:device:MediaServer:1");
        assert_eq!(req.mx_secs, 2);

        let invalid = "NOTIFY * HTTP/1.1\r\nST: ssdp:all\r\n\r\n";
        assert!(parse_msearch(invalid).is_none());
    }
}
