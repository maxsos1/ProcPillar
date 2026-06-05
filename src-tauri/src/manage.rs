//! Process control + log capture.
//!
//! We cannot read the stdout of a process we did not start (that needs
//! root + DTrace on macOS). So "show logs" works by *adopting* a process:
//! we read its argv/cwd, kill it, and re-spawn it ourselves under a **PTY**
//! (pseudo-terminal). The PTY matters: attached to a real terminal, CLI tools
//! line-buffer and emit color exactly like in a shell. With plain pipes most
//! tools switch to full buffering and their output never reaches us until the
//! buffer fills — which looked like "no logs".

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::sync::{Arc, Mutex};

use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

const MAX_LINES: usize = 5000;

pub struct ManagedProc {
    child: Box<dyn portable_pty::Child + Send + Sync>,
    /// Kept alive so the PTY stays open while the child runs.
    _master: Box<dyn MasterPty + Send>,
    logs: Arc<Mutex<VecDeque<String>>>,
    #[allow(dead_code)]
    pub command: String,
    program: String,
    args: Vec<String>,
    pub cwd: String,
}

#[derive(Default)]
pub struct Managed {
    map: Mutex<HashMap<u32, ManagedProc>>,
}

#[derive(Clone, Serialize)]
struct LogEvent {
    pid: u32,
    line: String,
}

impl Managed {
    pub fn pids(&self) -> HashSet<u32> {
        self.map.lock().unwrap().keys().copied().collect()
    }

    pub fn logs_for(&self, pid: u32) -> Vec<String> {
        self.map
            .lock()
            .unwrap()
            .get(&pid)
            .map(|mp| mp.logs.lock().unwrap().iter().cloned().collect())
            .unwrap_or_default()
    }
}

/// Stop a process. Managed children are killed and forgotten; anything else
/// gets a signal (SIGTERM, or SIGKILL when `force`).
pub fn stop(managed: &Managed, pid: u32, force: bool) -> Result<(), String> {
    if let Some(mut mp) = managed.map.lock().unwrap().remove(&pid) {
        let _ = mp.child.kill();
        let _ = mp.child.wait();
        return Ok(());
    }
    let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
    let rc = unsafe { libc::kill(pid as i32, sig) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("kill failed: {}", std::io::Error::last_os_error()))
    }
}

/// Adopt `pid`: re-spawn its command under a PTY with captured output.
/// Returns the new child's PID (the UI re-keys its log view to it).
pub fn restart_capture(app: &AppHandle, managed: &Managed, pid: u32, force: bool) -> Result<u32, String> {
    // Read argv/cwd/exe with `everything()` — the plain refresh omits cmd/cwd,
    // which would leave us re-spawning a bare interpreter (e.g. `node` with no
    // script → a Node REPL instead of the dev server).
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::everything(),
    );
    let p = sys
        .process(sysinfo::Pid::from_u32(pid))
        .ok_or("process not found")?;

    let exe = p
        .exe()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_default();
    let argv: Vec<String> = p
        .cmd()
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    let cwd = p
        .cwd()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_default();

    if exe.is_empty() && argv.is_empty() {
        return Err("nothing to restart (no command line available)".into());
    }

    // Safety net: never kill a process we cannot relaunch (system daemons, XPC
    // services such as a VPN's tunnel helper). The UI hides the button for these
    // too, but guard here so nothing destructive happens even if it's bypassed.
    let users = sysinfo::Users::new_with_refreshed_list();
    let user = p
        .user_id()
        .and_then(|u| users.get_user_by_id(u))
        .map(|u| u.name().to_string())
        .unwrap_or_default();
    if !force && !crate::registry::is_restartable(&exe.to_lowercase(), &user, !argv.is_empty()) {
        return Err("этот процесс нельзя безопасно перезапустить под управлением \
                    (системная или XPC-служба — её поднимает launchd)"
            .into());
    }

    // Prefer the absolute exe (preserves the exact node/python/etc. binary,
    // e.g. an nvm-managed version) and pass the original args after it.
    let program = if !exe.is_empty() { exe.clone() } else { argv[0].clone() };
    let args: Vec<String> = if argv.len() > 1 { argv[1..].to_vec() } else { Vec::new() };
    let command_str = if argv.is_empty() { program.clone() } else { argv.join(" ") };

    // Replace the old instance and let the port free up.
    unsafe { libc::kill(pid as i32, libc::SIGTERM) };
    std::thread::sleep(std::time::Duration::from_millis(400));
    unsafe { libc::kill(pid as i32, libc::SIGKILL) };

    // Build the PTY + command.
    let pty = native_pty_system()
        .openpty(PtySize { rows: 40, cols: 120, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| format!("openpty failed: {e}"))?;

    let mut cmd = CommandBuilder::new(&program);
    cmd.args(&args);
    if !cwd.is_empty() {
        cmd.cwd(&cwd);
    }
    for (k, v) in std::env::vars() {
        cmd.env(k, v);
    }
    cmd.env("PATH", augmented_path());
    cmd.env("FORCE_COLOR", "1");

    let child = pty
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("spawn failed for `{program}`: {e}"))?;
    let new_pid = child.process_id().unwrap_or(0);

    let reader = pty
        .master
        .try_clone_reader()
        .map_err(|e| format!("cannot read pty: {e}"))?;
    // Drop our handle to the slave so EOF arrives when the child exits.
    drop(pty.slave);

    let logs = Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LINES)));
    spawn_reader(app.clone(), new_pid, reader, logs.clone());

    managed.map.lock().unwrap().insert(
        new_pid,
        ManagedProc {
            child,
            _master: pty.master,
            logs,
            command: command_str,
            program,
            args,
            cwd,
        },
    );
    Ok(new_pid)
}

/// Hand a managed process off to Terminal.app: write a `.command` launcher that
/// `cd`s into the original cwd and re-runs the exact program, stop capturing it
/// here, then open it — so the process "moves" from ProcPillar into a real
/// terminal where the user has full native control.
pub fn handoff_terminal(managed: &Managed, pid: u32) -> Result<(), String> {
    let (program, args, cwd) = {
        let m = managed.map.lock().unwrap();
        let mp = m.get(&pid).ok_or("not a managed process")?;
        (mp.program.clone(), mp.args.clone(), mp.cwd.clone())
    };
    // End our capture before Terminal respawns (frees the port/resources).
    let _ = stop(managed, pid, false);
    run_in_terminal(&program, &args, &cwd, pid)
}

/// Re-run a *live* (un-captured) process in Terminal.app: read its command line,
/// kill it, relaunch it in a real terminal. Used by "capture directly in terminal".
pub fn terminal_run(pid: u32, force: bool) -> Result<(), String> {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::everything(),
    );
    let p = sys
        .process(sysinfo::Pid::from_u32(pid))
        .ok_or("process not found")?;
    let exe = p.exe().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
    let argv: Vec<String> = p.cmd().iter().map(|s| s.to_string_lossy().to_string()).collect();
    let cwd = p.cwd().map(|c| c.to_string_lossy().to_string()).unwrap_or_default();
    if exe.is_empty() && argv.is_empty() {
        return Err("nothing to run (no command line available)".into());
    }
    let users = sysinfo::Users::new_with_refreshed_list();
    let user = p
        .user_id()
        .and_then(|u| users.get_user_by_id(u))
        .map(|u| u.name().to_string())
        .unwrap_or_default();
    if !force && !crate::registry::is_restartable(&exe.to_lowercase(), &user, !argv.is_empty()) {
        return Err("системная или XPC-служба — её поднимает launchd".into());
    }
    let program = if !exe.is_empty() { exe } else { argv[0].clone() };
    let args = if argv.len() > 1 { argv[1..].to_vec() } else { Vec::new() };
    unsafe { libc::kill(pid as i32, libc::SIGTERM) };
    std::thread::sleep(std::time::Duration::from_millis(400));
    unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    run_in_terminal(&program, &args, &cwd, pid)
}

/// Write a `.command` launcher (cd + exec) and open it in Terminal.app.
fn run_in_terminal(program: &str, args: &[String], cwd: &str, tag: u32) -> Result<(), String> {
    let mut script = String::from("#!/bin/zsh\nclear\n");
    if !cwd.is_empty() {
        script.push_str(&format!("cd {} || exit 1\n", shq(cwd)));
    }
    script.push_str(&format!("echo '▶ ProcPillar → {}'\n", program.replace('\'', "")));
    script.push_str("exec");
    script.push_str(&format!(" {}", shq(program)));
    for a in args {
        script.push_str(&format!(" {}", shq(a)));
    }
    script.push('\n');

    let path = std::env::temp_dir().join(format!("procpillar-run-{tag}.command"));
    std::fs::write(&path, script).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
    }
    std::process::Command::new("open")
        .arg(&path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Single-quote a string for safe inclusion in a shell command.
fn shq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn spawn_reader(
    app: AppHandle,
    pid: u32,
    mut reader: Box<dyn Read + Send>,
    logs: Arc<Mutex<VecDeque<String>>>,
) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut acc = String::new();
        let emit = |line: String| {
            {
                let mut q = logs.lock().unwrap();
                if q.len() >= MAX_LINES {
                    q.pop_front();
                }
                q.push_back(line.clone());
            }
            let _ = app.emit("proc-log", LogEvent { pid, line });
        };
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break, // EOF — child exited
                Ok(n) => {
                    acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                    while let Some(idx) = acc.find('\n') {
                        let line: String = acc.drain(..=idx).collect();
                        emit(line.trim_end_matches(['\n', '\r']).to_string());
                    }
                    // Flush very long unterminated chunks (progress bars, etc.).
                    if acc.len() > 8192 {
                        emit(std::mem::take(&mut acc));
                    }
                }
                Err(_) => break,
            }
        }
        if !acc.is_empty() {
            emit(acc.clone());
        }
        emit("—— процесс завершился ——".to_string());
    });
}

/// GUI apps launched from Finder inherit a stripped PATH. Rebuild a usable one
/// so re-spawned `node`/`npm`/`python` and friends can find their tools.
fn augmented_path() -> String {
    let mut paths: Vec<String> = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        for p in [".local/bin", ".cargo/bin", ".bun/bin", ".deno/bin", "go/bin"] {
            paths.push(format!("{home}/{p}"));
        }
    }
    for p in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/usr/sbin",
        "/sbin",
    ] {
        paths.push(p.to_string());
    }
    if let Ok(existing) = std::env::var("PATH") {
        paths.push(existing);
    }
    paths.join(":")
}
