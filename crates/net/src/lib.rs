use std::io::Read;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use db_core::SshConfig;

const STARTUP_TIMEOUT: Duration = Duration::from_secs(20);
const PROBE_INTERVAL: Duration = Duration::from_millis(150);
const PROBE_TIMEOUT: Duration = Duration::from_millis(250);

pub struct Tunnel {
    child: Child,
    local_port: u16,
}

impl Tunnel {
    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    pub fn open(ssh: &SshConfig, target_host: &str, target_port: u16) -> Result<Self> {
        let local_port = free_port()?;
        let arguments = ssh_arguments(ssh, local_port, target_host, target_port);
        tracing::info!("opening ssh tunnel to {} (local port {local_port})", ssh.host);
        let mut child = Command::new("ssh")
            .args(&arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .context("could not start ssh; is OpenSSH installed?")?;

        let address = SocketAddr::from(([127, 0, 0, 1], local_port));
        let started = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                let mut message = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    stderr.read_to_string(&mut message).ok();
                }
                let message = message.trim();
                bail!(
                    "SSH tunnel to {} failed ({status}): {}",
                    ssh.host,
                    if message.is_empty() { "no details from ssh" } else { message }
                );
            }
            if TcpStream::connect_timeout(&address, PROBE_TIMEOUT).is_ok() {
                return Ok(Self { child, local_port });
            }
            if started.elapsed() > STARTUP_TIMEOUT {
                child.kill().ok();
                child.wait().ok();
                bail!("SSH tunnel to {} did not open within {} seconds", ssh.host, STARTUP_TIMEOUT.as_secs());
            }
            std::thread::sleep(PROBE_INTERVAL);
        }
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
        tracing::info!("closed ssh tunnel on local port {}", self.local_port);
    }
}

fn free_port() -> Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).context("no free local port for the SSH tunnel")?;
    Ok(listener.local_addr()?.port())
}

pub fn ssh_arguments(ssh: &SshConfig, local_port: u16, target_host: &str, target_port: u16) -> Vec<String> {
    let mut arguments = vec![
        "-N".to_string(),
        "-o".into(),
        "ExitOnForwardFailure=yes".into(),
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "ConnectTimeout=10".into(),
        "-o".into(),
        "ServerAliveInterval=30".into(),
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
        "-L".into(),
        format!("127.0.0.1:{local_port}:{target_host}:{target_port}"),
        "-p".into(),
        ssh.port.to_string(),
    ];
    if let Some(key) = ssh.key_path.as_deref().filter(|key| !key.trim().is_empty()) {
        arguments.extend(["-i".into(), expand_home(key.trim()), "-o".into(), "IdentitiesOnly=yes".into()]);
    }
    let destination = if ssh.user.trim().is_empty() {
        ssh.host.trim().to_string()
    } else {
        format!("{}@{}", ssh.user.trim(), ssh.host.trim())
    };
    arguments.push("--".into());
    arguments.push(destination);
    arguments
}

fn expand_home(path: &str) -> String {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => format!("{}/{rest}", home.to_string_lossy()),
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_safe_ssh_command() {
        let ssh = SshConfig {
            host: "db.example.com".into(),
            port: 2222,
            user: "deploy".into(),
            key_path: Some("/keys/id_ed25519".into()),
        };
        let arguments = ssh_arguments(&ssh, 40001, "10.0.0.5", 5432);
        assert!(arguments.contains(&"127.0.0.1:40001:10.0.0.5:5432".to_string()));
        assert!(arguments.contains(&"BatchMode=yes".to_string()));
        assert_eq!(arguments[arguments.len() - 2], "--");
        assert_eq!(arguments.last().unwrap(), "deploy@db.example.com");
        let key_index = arguments.iter().position(|argument| argument == "-i").unwrap();
        assert_eq!(arguments[key_index + 1], "/keys/id_ed25519");
    }

    #[test]
    fn host_alias_without_user_or_key() {
        let ssh = SshConfig {
            host: "prod-bastion".into(),
            port: 22,
            user: String::new(),
            key_path: None,
        };
        let arguments = ssh_arguments(&ssh, 1, "localhost", 3306);
        assert_eq!(arguments.last().unwrap(), "prod-bastion");
        assert!(!arguments.contains(&"-i".to_string()));
    }

    #[test]
    fn reports_ssh_failures() {
        let ssh = SshConfig {
            host: "invalid.host.strata.test".into(),
            port: 22,
            user: "nobody".into(),
            key_path: None,
        };
        let error = Tunnel::open(&ssh, "localhost", 5432).err().expect("tunnel should fail");
        assert!(format!("{error:#}").contains("SSH tunnel to invalid.host.strata.test failed"), "{error:#}");
    }
}
