// Throwaway diagnostic: print the ancestry of a PID exactly as sysinfo sees it.
//   cargo run --example anc <pid>
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

fn main() {
    let pid: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1);
    let mut s = System::new();
    s.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::everything(),
    );
    let mut cur = Some(Pid::from_u32(pid));
    let mut d = 0;
    while let Some(p) = cur {
        if d > 25 {
            break;
        }
        match s.process(p) {
            Some(proc) => {
                println!(
                    "{:>7} name={:<24} parent={:?}\n        exe={:?}",
                    p.as_u32(),
                    proc.name().to_string_lossy(),
                    proc.parent().map(|x| x.as_u32()),
                    proc.exe().map(|e| e.to_string_lossy().to_string()),
                );
                cur = proc.parent();
            }
            None => {
                println!("{:>7} <NOT IN SYSINFO MAP>", p.as_u32());
                break;
            }
        }
        d += 1;
    }
}
