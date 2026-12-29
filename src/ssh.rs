//! The only module that runs ssh.

use std::{
    cell::Cell,
    fmt,
    io::Write,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail};

use crate::config::Name;

/// What ssh itself exits with when it could not connect.
const NO_CONNECTION: i32 = 255;

pub(crate) struct Server<'c> {
    hosts: &'c [Name],
    /// The host that answered last, so that being away from home costs one timeout and not one per call.
    current: Cell<usize>,
}

#[derive(Debug)]
pub(crate) struct Unreachable {
    reason: String,
}

impl fmt::Display for Unreachable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "the server does not answer over SSH: {}", self.reason)?;
        writeln!(out, "  Away from home? Check that Tailscale is on.")?;
        write!(out, "  Did it restart? With FileVault it waits for a password: ssh to it from the home network.")
    }
}

impl std::error::Error for Unreachable {}

#[derive(Debug)]
pub(crate) struct NoHosts;

impl fmt::Display for NoHosts {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(
            "this needs SSH to the server, and the config has no ssh hosts. `oml claude` and `oml codex` work without",
        )
    }
}

impl std::error::Error for NoHosts {}

impl<'c> Server<'c> {
    pub(crate) fn new(hosts: &'c [Name]) -> Result<Self, NoHosts> {
        if hosts.is_empty() { Err(NoHosts) } else { Ok(Self { hosts, current: Cell::new(0) }) }
    }

    /// Runs a shell script on the first host that answers and returns what it printed.
    /// The script may run again on the next host if the connection drops, so it must be safe to repeat.
    pub(crate) fn run(&self, script: &str) -> Result<String> {
        let mut reason = String::new();
        for step in 0..self.hosts.len() {
            let index = (self.current.get() + step) % self.hosts.len();
            let host = &self.hosts[index];
            let mut child = Command::new("ssh")
                .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=4"])
                .args(["-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=2"])
                .args(["--", host.as_str(), "sh -s"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .context("could not run ssh")?;
            if let Some(mut stdin) = child.stdin.take() {
                // Fails when ssh is already gone. Its exit status below says why.
                stdin.write_all(script.as_bytes()).ok();
            }
            let output = child.wait_with_output()?;
            let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            if output.status.code() == Some(NO_CONNECTION) {
                reason = error;
                continue;
            }
            self.current.set(index);
            if !output.status.success() {
                bail!("the server answered: {}", if error.is_empty() { output.status.to_string() } else { error });
            }
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        Err(Unreachable { reason }.into())
    }

    /// Hands this terminal to a command on the host that answered last. Returns only when that fails.
    pub(crate) fn hand_over(&self, command: &str) -> Result<()> {
        let host = &self.hosts[self.current.get()];
        Err(Command::new("ssh").args(["-t", "--", host.as_str(), command]).exec()).context("could not run ssh")
    }
}
