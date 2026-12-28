//! The network results of the System Commands: IP and MAC addresses.
use super::{Action, Item, matcher, plugins::extra};
use crate::app::tr;

/// What Windows says of one adapter.
#[derive(Clone, Default)]
pub struct Adapter {
    pub connection: String,
    pub description: String,
    pub mac: String,
    /// The IANA interface type.
    pub kind: u32,
    pub bits_per_second: u64,
    pub up: bool,
    pub suffix: String,
    pub ipv4: String,
    pub mask: String,
    pub ipv6: Vec<String>,
    pub gateways: Vec<String>,
    pub dns: Vec<String>,
    pub dhcp: Vec<String>,
    pub wins: Vec<String>,
}

fn kind(of: u32) -> &'static str {
    match of {
        71 => tr("Wireless LAN", "Red inalámbrica"),
        131 => tr("Tunnel", "Túnel"),
        243 | 244 => tr("Mobile broadband", "Banda ancha móvil"),
        _ => tr("Cable", "Cable de red"),
    }
}

fn speed(bits: u64) -> String {
    // Unknown speeds come as all ones.
    match bits {
        u64::MAX => String::new(),
        1_000_000_000.. => format!("{} Gbps", (bits as f64 / 1e8).round() / 10.),
        _ => format!("{} Mbps", bits / 1_000_000),
    }
}

fn line(out: &mut String, label: &str, value: &str) {
    if !value.is_empty() {
        out.push_str(&format!("{label}: {value}\n"));
    }
}

fn adapter_details(a: &Adapter) -> String {
    let mut out = String::new();
    line(&mut out, tr("Adapter name", "Nombre del adaptador"), &a.description);
    line(&mut out, tr("Physical address (MAC)", "Dirección física (MAC)"), &a.mac);
    line(&mut out, tr("Speed", "Velocidad"), &speed(a.bits_per_second));
    line(&mut out, tr("Type", "Tipo"), kind(a.kind));
    line(&mut out, tr("State", "Estado"), if a.up { tr("Connected", "Conectado") } else { tr("Disconnected", "Desconectado") });
    line(&mut out, tr("Connection name", "Nombre de la conexión"), &a.connection);
    out
}

fn connection_details(a: &Adapter) -> String {
    let mut out = adapter_details(a);
    line(&mut out, tr("DNS suffix", "Sufijo DNS"), &a.suffix);
    line(&mut out, tr("IPv4 address", "Dirección IPv4"), &a.ipv4);
    line(&mut out, tr("IPv4 subnet mask", "Máscara de subred IPv4"), &a.mask);
    line(&mut out, tr("IPv6 address", "Dirección IPv6"), &a.ipv6.join(", "));
    line(&mut out, tr("Default gateway", "Puerta de enlace predeterminada"), &a.gateways.join(", "));
    line(&mut out, tr("DHCP servers", "Servidores DHCP"), &a.dhcp.join(", "));
    line(&mut out, tr("DNS servers", "Servidores DNS"), &a.dns.join(", "));
    line(&mut out, tr("WINS servers", "Servidores WINS"), &a.wins.join(", "));
    out
}

/// Whether a global search is about addresses.
pub fn wanted(search: &str) -> bool {
    let lower = search.to_lowercase();
    ["ip", "mac", "address", tr("address", "dirección")].iter().any(|w| lower.starts_with(w))
}

pub fn items(search: &str, adapters: &[Adapter], reduce: bool) -> Vec<Item> {
    let mut all = adapters.to_vec();
    // IPv4 first.
    all.sort_by(|a, b| b.ipv4.cmp(&a.ipv4));
    let mut out = vec![];
    for a in &all {
        let six = a.ipv6.first().cloned().unwrap_or_default();
        let rows = [
            (&a.ipv4, format!("{} {}", tr("IPv4 address of", "Dirección IPv4 de"), a.connection), connection_details(a)),
            (&six, format!("{} {}", tr("IPv6 address of", "Dirección IPv6 de"), a.connection), connection_details(a)),
            (&a.mac, format!("{} {} ({})", tr("MAC address of", "Dirección MAC de"), a.description, a.connection), adapter_details(a)),
        ];
        for (value, what, details) in rows {
            let sub = format!("{what} - {}", tr("Copy to clipboard", "Copiar al portapapeles"));
            let score = matcher::score(search, &sub);
            if value.is_empty() || (score == 0 && !search.is_empty()) {
                continue;
            }
            let score = if reduce { score * 65 / 100 } else { score };
            let mut item = Item::new(value.clone(), sub, "networkAdapter", score, Action::Copy(value.clone()));
            item.menu = vec![extra('\u{E8C8}', tr("Copy details (Ctrl+C)", "Copiar los detalles (Ctrl+C)"), (b'C' as u16, true, false), Action::Copy(details))];
            out.push(item);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_addresses() {
        let a = Adapter { connection: "Ethernet".into(), description: "Card".into(), mac: "AABBCCDDEEFF".into(), ipv4: "10.0.0.2".into(), bits_per_second: 2_500_000_000, ..Default::default() };
        let out = items("", std::slice::from_ref(&a), false);
        assert_eq!(out.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["10.0.0.2", "AABBCCDDEEFF"]);
        let Action::Copy(details) = &out[0].menu[0].action else { panic!() };
        assert!(details.contains("Speed: 2.5 Gbps\n") && details.contains("IPv4 address: 10.0.0.2"));
        assert_eq!(items("mac", std::slice::from_ref(&a), false).len(), 1);
        assert!(items("mac", &[a], true)[0].score > 0);
        assert!(wanted("IP") && wanted("mac x") && !wanted("shut"));
    }
}
