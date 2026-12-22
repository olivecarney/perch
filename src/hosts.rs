//! Host header allowlist: a DNS-rebinding page reaches Perch under its own name.
use std::{collections::HashSet, net::Ipv6Addr};

pub struct AllowedHosts(HashSet<String>);

impl AllowedHosts {
    /// `extra` is the comma-separated value of `PERCH_ALLOWED_HOSTS`.
    pub fn new(machine: Option<&str>, extra: &str) -> Self {
        let mut names = HashSet::from(["localhost".to_owned()]);
        if let Some(machine) = machine.and_then(name) {
            for suffix in [".local", ".lan", ".home.arpa"] {
                names.insert(format!("{machine}{suffix}"));
            }
            names.insert(machine);
        }
        for entry in extra.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            match name(entry) {
                Some(entry) => {
                    names.insert(entry);
                }
                None => eprintln!(
                    "Ignoring invalid PERCH_ALLOWED_HOSTS entry {entry:?}: use an exact hostname without a scheme, port or wildcard."
                ),
            }
        }
        Self(names)
    }

    /// Checks a `Host` value: a name or IP literal with an optional port.
    pub fn allows(&self, host: &str) -> bool {
        if let Some(rest) = host.strip_prefix('[') {
            return rest.split_once(']').is_some_and(|(address, port)| {
                address.parse::<Ipv6Addr>().is_ok()
                    && (port.is_empty() || port.strip_prefix(':').is_some_and(valid_port))
            });
        }
        let host = match host.split_once(':') {
            Some((host, port)) if valid_port(port) => host,
            Some(_) => return false,
            None => host,
        };
        name(host).is_some_and(|host| {
            host.parse::<std::net::Ipv4Addr>().is_ok() || self.0.contains(&host)
        })
    }
}

fn valid_port(port: &str) -> bool {
    port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
}

/// Lowercases a hostname and drops one trailing dot; `None` if malformed.
fn name(value: &str) -> Option<String> {
    let value = value.strip_suffix('.').unwrap_or(value);
    let valid = value.split('.').all(|label| {
        !label.is_empty()
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    });
    valid.then(|| value.to_ascii_lowercase())
}

/// The machine's hostname, read once at startup.
pub fn machine_hostname() -> Option<String> {
    let hostname = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .or_else(|| {
            // Systems without procfs, such as macOS development machines.
            let output = std::process::Command::new("hostname").output().ok()?;
            String::from_utf8(output.stdout).ok()
        })?;
    Some(hostname.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts() -> AllowedHosts {
        AllowedHosts::new(
            Some("Perch"),
            " perch.example.com ,Dash.Example.org.,, https://bad.example, *.wild.example,port.example:80",
        )
    }

    #[test]
    fn allows_ip_literals_machine_names_and_configured_names() {
        for host in [
            "127.0.0.1",
            "192.168.1.5:3000",
            "10.0.0.1.",
            "[::1]",
            "[2001:DB8::1]:80",
            "[::ffff:192.168.1.5]",
            "localhost",
            "LOCALHOST:3000",
            "localhost.",
            "perch",
            "PERCH.local:80",
            "perch.lan",
            "perch.home.arpa.:80",
            "perch.example.com",
            "Perch.Example.Com.:443",
            "dash.example.org",
        ] {
            assert!(hosts().allows(host), "{host}");
        }
    }

    #[test]
    fn rejects_other_names_and_malformed_values() {
        for host in [
            "",
            ".",
            ":80",
            "evil.example",
            "perch.evil.example",
            "sub.perch.example.com",
            "example.com",
            "bad.example",
            "a.wild.example",
            "port.example",
            "127.0.0.1.evil.example",
            "localhost..",
            "localhost:",
            "localhost:abc",
            "localhost:+80",
            "localhost:65536",
            "localhost:80:80",
            "user@localhost",
            "localhost/",
            " localhost",
            "localhost,evil.example",
            "::1",
            "[::1",
            "[::1]80",
            "[::1]:",
            "[::1%eth0]",
            "[127.0.0.1]",
            "[localhost]",
            "256.1.1.1",
            "2130706433",
        ] {
            assert!(!hosts().allows(host), "{host}");
        }
    }

    #[test]
    fn unusable_machine_hostnames_add_nothing() {
        for machine in [None, Some(""), Some("bad name")] {
            let hosts = AllowedHosts::new(machine, "");
            assert!(hosts.allows("localhost"));
            assert!(!hosts.allows(".local") && !hosts.allows("perch"));
        }
    }
}
