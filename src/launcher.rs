//! Launcher output and browser navigation use the bound listener, not shell defaults.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::process::{Command, Stdio};

fn studio_url(address: SocketAddr) -> String {
    let ip = match address.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    format!("http://{}/", SocketAddr::new(ip, address.port()))
}

fn browser_command(url: &str, os: &str) -> Command {
    match os {
        "windows" => {
            let mut command = Command::new("cmd.exe");
            command.args(["/D", "/C", "start", "", url]);
            command
        }
        "macos" => {
            let mut command = Command::new("open");
            command.arg(url);
            command
        }
        _ => {
            let mut command = Command::new("xdg-open");
            command.arg(url);
            command
        }
    }
}

pub fn announce(address: SocketAddr, profile: &str, tcp_port: u16) {
    let url = studio_url(address);
    println!("Ouranix Studio: {url}");
    println!("Manual: {url}manual");
    println!("MCP ({profile}): {url}mcp");
    if tcp_port == 0 {
        println!("Pure-TCP: DISABLED");
    } else {
        println!("Pure-TCP: {}", SocketAddr::new(address.ip(), tcp_port));
    }
    let _ = std::io::Write::flush(&mut std::io::stdout());
    if std::env::var_os("OURANIX_NO_BROWSER").as_deref() != Some(std::ffi::OsStr::new("1")) {
        // Run separately and reap the opener without blocking the HTTP server startup.
        std::thread::spawn(move || {
            let result = browser_command(&url, std::env::consts::OS)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match result {
                Ok(status) if status.success() => {}
                result => {
                    eprintln!("[Ouranix] Cannot open browser ({result:?}). Open {url} manually.")
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_urls_use_bound_ports_and_map_wildcard_hosts_to_loopback() {
        for (address, url) in [
            ("127.0.0.1:18760", "http://127.0.0.1:18760/"),
            ("0.0.0.0:18761", "http://127.0.0.1:18761/"),
            ("[::]:18762", "http://[::1]:18762/"),
            ("192.168.1.10:18763", "http://192.168.1.10:18763/"),
        ] {
            assert_eq!(studio_url(address.parse().unwrap()), url);
        }
    }

    #[test]
    fn every_browser_command_receives_the_resolved_studio_url() {
        let url = studio_url("127.0.0.1:18760".parse().unwrap());
        for (os, program, expected) in [
            (
                "windows",
                "cmd.exe",
                vec!["/D", "/C", "start", "", url.as_str()],
            ),
            ("macos", "open", vec![url.as_str()]),
            ("linux", "xdg-open", vec![url.as_str()]),
        ] {
            let command = browser_command(&url, os);
            assert_eq!(command.get_program(), program);
            assert_eq!(command.get_args().collect::<Vec<_>>(), expected);
        }
    }
}
