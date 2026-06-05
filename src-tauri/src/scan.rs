//! The scanner: turns the raw OS process table into enriched `Proc` rows with
//! listening ports, an attributed source, a recognised kind and a Dev/App/System
//! category used by the scope slider.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use netstat2::{
    get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState,
};
use serde::Serialize;
use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System, Users};

use crate::registry;

#[derive(Serialize, Clone)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub exe: String,
    pub cmd: String,
    pub cwd: String,
    pub cpu: f32,
    pub mem: u64,
    pub uptime: u64,
    pub user: String,
    pub ports: Vec<u16>,
    pub source_id: String,
    pub source_label: String,
    pub kind_id: String,
    pub kind_label: String,
    pub eco: String,
    /// "dev" | "app" | "system"
    pub category: String,
    pub managed: bool,
    /// Safe to kill + re-spawn under capture (excludes system/XPC/daemon).
    pub restartable: bool,
}

pub struct Scanner {
    sys: System,
    users: Users,
    icons: Arc<crate::icons::Icons>,
}

impl Scanner {
    pub fn new(icons: Arc<crate::icons::Icons>) -> Self {
        Self {
            sys: System::new_all(),
            users: Users::new_with_refreshed_list(),
            icons,
        }
    }

    pub fn snapshot(&mut self, managed: &HashSet<u32>) -> Vec<Proc> {
        // `everything()` is what pulls cmd + cwd (the plain refresh skips them),
        // so processes that start *after* launch still get classified and can be
        // restarted with their real argv.
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::everything(),
        );
        let ports = listening_ports();
        // sysinfo can't read the parent of root-owned processes (e.g. `login`),
        // which breaks ancestry walks. `ps` reports ppid for every process, so we
        // build the parent map from it and walk that instead.
        let ppids = ppid_map();
        let procs = self.sys.processes();
        let own = std::process::id();

        let mut out = Vec::with_capacity(procs.len());
        for (pid, p) in procs {
            let pid_u = pid.as_u32();
            if pid_u == own {
                continue;
            }

            let name = p.name().to_string_lossy().to_string();
            let exe = p
                .exe()
                .map(|e| e.to_string_lossy().to_string())
                .unwrap_or_default();
            let cmd = p
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let cwd = p
                .cwd()
                .map(|c| c.to_string_lossy().to_string())
                .unwrap_or_default();
            let ppid = ppids.get(&pid_u).copied().unwrap_or(0);
            let user = p
                .user_id()
                .and_then(|uid| self.users.get_user_by_id(uid))
                .map(|u| u.name().to_string())
                .unwrap_or_default();

            let exe_lower = exe.to_lowercase();
            let cmd_lower = cmd.to_lowercase();
            let exe_base = exe_lower.rsplit('/').next().unwrap_or("").to_string();

            let (source_id, source_label, source_exe) = attribute_source(procs, &ppids, pid_u);
            self.icons.note(&source_id, &source_exe);
            let kind = registry::match_kind(&exe_base, &cmd_lower);
            let pports = ports.get(&pid_u).cloned().unwrap_or_default();

            let agent = registry::is_agent_source(&source_id);
            let category = categorize(&exe_lower, &user, kind.is_some(), !pports.is_empty(), agent);
            let restartable = registry::is_restartable(&exe_lower, &user, !cmd.is_empty());

            let (kind_id, kind_label, eco) = match kind {
                Some(k) => (k.id.to_string(), k.label.to_string(), k.eco.to_string()),
                None => (String::new(), String::new(), String::new()),
            };

            out.push(Proc {
                pid: pid_u,
                ppid,
                name,
                exe,
                cmd,
                cwd,
                cpu: p.cpu_usage(),
                mem: p.memory(),
                uptime: p.run_time(),
                user,
                ports: pports,
                source_id,
                source_label,
                kind_id,
                kind_label,
                eco,
                category,
                managed: managed.contains(&pid_u),
                restartable,
            });
        }
        out
    }
}

/// Walk the parent chain from `start` upward, returning the first recognised
/// launcher. Falls back to `("unknown", "Unknown")`.
/// Walk from the process upward; the closest ancestor that is either a known
/// launcher *or* lives in an `.app` bundle becomes the source. This makes GUI
/// apps (Telegram, Spotify…) attribute to themselves with their real icon and
/// keeps "Unknown" for genuine CLI/daemon trees only.
fn attribute_source(
    procs: &HashMap<Pid, Process>,
    ppids: &HashMap<u32, u32>,
    start: u32,
) -> (String, String, String) {
    let mut cur = start;
    let mut depth = 0;
    loop {
        if depth > 64 {
            break;
        }
        if let Some(p) = procs.get(&Pid::from_u32(cur)) {
            let exe = exe_of(p);
            if let Some((id, label)) =
                registry::match_launcher(&exe.to_lowercase(), &name_l(p), &cmd_l(p))
            {
                return (id.to_string(), label.to_string(), exe);
            }
            if let Some((id, label)) = app_from_exe(&exe) {
                return (id, label, exe);
            }
        }
        let next = ppids.get(&cur).copied().unwrap_or(0);
        if next == 0 || next == cur {
            break;
        }
        cur = next;
        depth += 1;
    }
    // Reached the top of the tree with no GUI app / launcher: a launchd-managed
    // daemon (nginx, postgres, brew services…) rather than a true Unknown.
    if cur == 1 {
        return ("launchd".to_string(), "Службы".to_string(), String::new());
    }
    ("unknown".to_string(), "Unknown".to_string(), String::new())
}

/// PID → PPID for every process, via `ps` (reliable even for root-owned
/// processes, unlike sysinfo's `parent()`).
fn ppid_map() -> HashMap<u32, u32> {
    let mut m = HashMap::new();
    if let Ok(out) = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid="])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let mut it = line.split_whitespace();
            if let (Some(a), Some(b)) = (it.next(), it.next()) {
                if let (Ok(pid), Ok(ppid)) = (a.parse::<u32>(), b.parse::<u32>()) {
                    m.insert(pid, ppid);
                }
            }
        }
    }
    m
}

fn exe_of(p: &Process) -> String {
    p.exe().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()
}
fn name_l(p: &Process) -> String {
    p.name().to_string_lossy().to_lowercase()
}
fn cmd_l(p: &Process) -> String {
    p.cmd().iter().map(|s| s.to_string_lossy().to_lowercase()).collect::<Vec<_>>().join(" ")
}

/// `/Applications/Telegram.app/Contents/MacOS/Telegram` → ("app:telegram", "Telegram").
/// Uses the *outermost* `.app` so Electron helper bundles map to the top app.
fn app_from_exe(exe: &str) -> Option<(String, String)> {
    let lower = exe.to_lowercase();
    let end = if let Some(idx) = lower.find(".app/") {
        idx + 4
    } else if lower.ends_with(".app") {
        exe.len()
    } else {
        return None;
    };
    let file = exe[..end].rsplit('/').next()?;
    let name = file.strip_suffix(".app").unwrap_or(file);
    if name.is_empty() {
        return None;
    }
    Some((format!("app:{}", name.to_lowercase()), name.to_string()))
}

/// Bucket a process for the Dev / Apps / All scope slider.
fn categorize(
    exe_lower: &str,
    user: &str,
    has_kind: bool,
    has_ports: bool,
    agent_descendant: bool,
) -> String {
    // Dev: a recognised tool, anything listening on a port, or anything an AI
    // agent spawned — the headline use-case.
    if has_kind || has_ports || agent_descendant {
        return "dev".to_string();
    }
    if exe_lower.contains(".app/") {
        return "app".to_string();
    }
    let system_user = user == "root" || user.starts_with('_') || user.is_empty();
    if registry::is_system_path(exe_lower) || system_user {
        return "system".to_string();
    }
    "app".to_string()
}

/// Map PID → sorted, de-duplicated list of TCP ports it is LISTENing on.
fn listening_ports() -> HashMap<u32, Vec<u16>> {
    let mut map: HashMap<u32, Vec<u16>> = HashMap::new();
    let flags = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
    if let Ok(sockets) = get_sockets_info(flags, ProtocolFlags::TCP) {
        for si in sockets {
            if let ProtocolSocketInfo::Tcp(tcp) = si.protocol_socket_info {
                if tcp.state == TcpState::Listen {
                    for pid in si.associated_pids {
                        let entry = map.entry(pid).or_default();
                        if !entry.contains(&tcp.local_port) {
                            entry.push(tcp.local_port);
                        }
                    }
                }
            }
        }
    }
    for v in map.values_mut() {
        v.sort_unstable();
    }
    map
}
