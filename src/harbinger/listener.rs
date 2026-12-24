//! Startup listener bind diagnostics.
//!
//! When a listener cannot bind, the startup error must name the address that
//! failed. When the port is already in use it also names the listening
//! process, so the operator sees what is occupying the port (for example
//! Ether holding the Plex port 32400) instead of a bare
//! `Os { code: 48, kind: AddrInUse, ... }` debug dump.

use std::fmt;
use std::net::SocketAddr;
#[cfg(any(unix, windows))]
use std::process::Command;

/// A startup failure whose Display/Debug is a plain sentence naming what
/// failed, instead of the raw `io::Error` Debug shape that the process's
/// `Result` termination prints on stderr (`Error: Os { code: 48, ... }`).
pub(crate) struct StartupError(String);

impl fmt::Debug for StartupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl fmt::Display for StartupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for StartupError {}

/// One process holding a listening TCP port.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PortOwner {
    pub(crate) pid: u32,
    pub(crate) name: String,
}

impl fmt::Display for PortOwner {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.name.is_empty() {
            write!(formatter, "pid {}", self.pid)
        } else {
            write!(formatter, "{} (pid {})", self.name, self.pid)
        }
    }
}

/// The startup error for a failed listener bind: names the listener, the
/// address, the OS error, and on `AddrInUse` the listening process when the
/// OS reports one.
pub(crate) fn bind_error(
    listener: &str,
    address: SocketAddr,
    error: &std::io::Error,
) -> Box<dyn std::error::Error> {
    let mut message = format!("could not bind {listener} on {address}: {error}");
    if error.kind() == std::io::ErrorKind::AddrInUse {
        let owners = port_owners(address.port());
        if !owners.is_empty() {
            let owners = owners
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            message.push_str(&format!("; port {} is held by {owners}", address.port()));
        }
    }
    Box::new(StartupError(message))
}

/// Find the processes listening on TCP `port`; empty when the lookup is
/// unavailable or yields nothing. Best effort: a missing OS tool never turns
/// the startup error into a different failure.
pub(crate) fn port_owners(port: u16) -> Vec<PortOwner> {
    #[cfg(unix)]
    {
        let owners = lsof_port_owners(port);
        if !owners.is_empty() {
            return owners;
        }
        #[cfg(target_os = "linux")]
        {
            return proc_port_owners(port);
        }
        #[cfg(not(target_os = "linux"))]
        {
            Vec::new()
        }
    }
    #[cfg(windows)]
    {
        windows_port_owners(port)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = port;
        Vec::new()
    }
}

/// Ask `lsof` for the TCP listeners on `port` and parse its `-F` output.
#[cfg(unix)]
fn lsof_port_owners(port: u16) -> Vec<PortOwner> {
    let Ok(output) = Command::new("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-Fpc"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    parse_lsof_owners(&String::from_utf8_lossy(&output.stdout))
}

/// Parse `lsof -Fpc` output (`p<pid>` / `c<command>` lines) into owners.
#[cfg(any(unix, test))]
fn parse_lsof_owners(output: &str) -> Vec<PortOwner> {
    let mut owners: Vec<PortOwner> = Vec::new();
    let mut pid: Option<u32> = None;
    for line in output.lines() {
        let mut chars = line.chars();
        let Some(field) = chars.next() else { continue };
        let value = chars.as_str();
        match field {
            'p' => pid = value.trim().parse().ok(),
            'c' => {
                let Some(pid) = pid else { continue };
                if owners.iter().any(|owner| owner.pid == pid) {
                    continue;
                }
                owners.push(PortOwner {
                    pid,
                    name: value.trim().to_owned(),
                });
            }
            _ => {}
        }
    }
    owners.sort_by_key(|owner| owner.pid);
    owners
}

/// Parse the listening-socket inodes for `port` out of `/proc/net/tcp`
/// contents (the `local_address` column ends in the hex port, state `0A` is
/// LISTEN, and the inode is the 10th column).
#[cfg(any(target_os = "linux", test))]
fn proc_tcp_listen_inodes(contents: &str, port: u16) -> Vec<String> {
    let mut inodes = Vec::new();
    for line in contents.lines().skip(1) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() < 10 || fields[3] != "0A" {
            continue;
        }
        let Some((_, port_hex)) = fields[1].rsplit_once(':') else {
            continue;
        };
        if u16::from_str_radix(port_hex, 16).ok() != Some(port) {
            continue;
        }
        inodes.push(fields[9].to_owned());
    }
    inodes
}

/// Pure-Rust Linux fallback for images without `lsof`: match the port's
/// listening socket inodes against every process's `/proc/<pid>/fd` links.
#[cfg(target_os = "linux")]
fn proc_port_owners(port: u16) -> Vec<PortOwner> {
    let mut inodes = Vec::new();
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        if let Ok(contents) = std::fs::read_to_string(table) {
            inodes.extend(proc_tcp_listen_inodes(&contents, port));
        }
    }
    if inodes.is_empty() {
        return Vec::new();
    }
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut owners = Vec::new();
    for process in processes.flatten() {
        let Some(pid) = process
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(descriptors) = std::fs::read_dir(process.path().join("fd")) else {
            continue;
        };
        let holds_port = descriptors.flatten().any(|descriptor| {
            let Ok(target) = std::fs::read_link(descriptor.path()) else {
                return false;
            };
            let target = target.to_string_lossy();
            let Some(inode) = target
                .strip_prefix("socket:[")
                .and_then(|rest| rest.strip_suffix(']'))
            else {
                return false;
            };
            inodes.iter().any(|candidate| candidate == inode)
        });
        if holds_port {
            let name = std::fs::read_to_string(process.path().join("comm"))
                .map(|name| name.trim().to_owned())
                .unwrap_or_default();
            owners.push(PortOwner { pid, name });
        }
    }
    owners.sort_by_key(|owner| owner.pid);
    owners
}

/// Parse `netstat -ano -p tcp` output for the PID listening on `port`.
#[cfg(any(windows, test))]
fn parse_netstat_listening_pids(output: &str, port: u16) -> Vec<u32> {
    let suffix = format!(":{port}");
    let mut pids = Vec::new();
    for line in output.lines() {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() < 5
            || !fields[0].eq_ignore_ascii_case("TCP")
            || !fields[1].ends_with(&suffix)
            || !fields[3].eq_ignore_ascii_case("LISTENING")
        {
            continue;
        }
        if let Ok(pid) = fields[4].parse::<u32>() {
            if !pids.contains(&pid) {
                pids.push(pid);
            }
        }
    }
    pids
}

/// Windows: `netstat -ano` names the PID; `sysinfo` resolves its name.
#[cfg(windows)]
fn windows_port_owners(port: u16) -> Vec<PortOwner> {
    let Ok(output) = Command::new("netstat").args(["-ano", "-p", "tcp"]).output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let pids = parse_netstat_listening_pids(&String::from_utf8_lossy(&output.stdout), port);
    pids.into_iter()
        .map(|pid| PortOwner {
            pid,
            name: windows_process_name(pid),
        })
        .collect()
}

#[cfg(windows)]
fn windows_process_name(pid: u32) -> String {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
    let Ok(mut system) = System::new_with_specifics(RefreshKind::nothing()) else {
        return String::new();
    };
    let pids = [Pid::from_u32(pid)];
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&pids),
        true,
        ProcessRefreshKind::nothing(),
    );
    system
        .process(Pid::from_u32(pid))
        .map(|process| process.name().to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    #[test]
    fn bind_error_names_listener_and_address() {
        let address = "0.0.0.0:32400".parse::<SocketAddr>().unwrap();
        let error = std::io::Error::new(ErrorKind::AddrInUse, "Address already in use");
        let failure = bind_error("Plex API listener", address, &error);
        let displayed = failure.to_string();
        assert!(displayed.contains("Plex API listener"), "{displayed}");
        assert!(displayed.contains("0.0.0.0:32400"), "{displayed}");
        assert!(displayed.contains("Address already in use"), "{displayed}");
        // The process termination prints Debug; it must read like Display,
        // not like `Os { code: 48, ... }`.
        let debugged = format!("{failure:?}");
        assert_eq!(debugged, displayed);
        assert!(!debugged.contains("Os {"), "{debugged}");
    }

    #[test]
    fn bind_error_includes_the_listening_process_on_a_real_conflict() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let error = std::net::TcpListener::bind(address)
            .err()
            .expect("rebinding a bound port must fail");
        let failure = bind_error("web UI listener", address, &error);
        let displayed = failure.to_string();
        assert!(displayed.contains(&address.to_string()), "{displayed}");
        assert!(displayed.contains("web UI listener"), "{displayed}");
        #[cfg(unix)]
        if let Some(owner) = port_owners(address.port()).first() {
            assert_eq!(owner.pid, std::process::id(), "{displayed}");
            assert!(
                displayed.contains(&std::process::id().to_string()),
                "{displayed}"
            );
        }
    }

    #[test]
    fn lsof_output_is_parsed_into_owners() {
        let owners = parse_lsof_owners("p1055\ncether\np4321\nccaddy\np1055\ncether\n");
        assert_eq!(
            owners,
            vec![
                PortOwner {
                    pid: 1055,
                    name: "ether".to_owned(),
                },
                PortOwner {
                    pid: 4321,
                    name: "caddy".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn proc_tcp_table_finds_only_the_listening_port() {
        let contents = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
            0: 00000000:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 12345 1 0000000000000000 100 0 0 10 0\n\
            1: 0100007F:0BB8 0100007F:D431 01 00000000:00000000 00:00000000 00000000  1000        0 22222 1 0000000000000000 20 4 30 10 -1\n\
            2: 00000000:0BB9 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 33333 1 0000000000000000 100 0 0 10 0\n";
        assert_eq!(proc_tcp_listen_inodes(contents, 3000), vec!["12345"]);
    }

    #[test]
    fn netstat_output_finds_only_the_listening_pid() {
        let output = "Active Connections\n\
              Proto  Local Address          Foreign Address        State           PID\n\
              TCP    0.0.0.0:32400          0.0.0.0:0              LISTENING       1055\n\
              TCP    0.0.0.0:32400          10.0.0.5:52344         ESTABLISHED     2000\n\
              TCP    127.0.0.1:32401        0.0.0.0:0              LISTENING       3000\n";
        assert_eq!(parse_netstat_listening_pids(output, 32400), vec![1055]);
    }
}
