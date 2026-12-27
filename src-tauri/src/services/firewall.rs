//! Windows' firewall, for the Server Picker: which rules are there, and
//! changing them with an administrator's rights.
//!
//! DCMM runs without those rights. For a change it starts itself once more,
//! which makes Windows ask the player. That second copy reads the plan, calls
//! `netsh` and ends: it has no window, opens no connection, and does nothing
//! but what a plan can say (`dcmm_core::relays::Plan::read`). Whether it
//! worked is read from the rules afterwards.

use dcmm_core::relays::{Plan, Rule};
use std::path::Path;

/// Starts DCMM as the helper: `--firewall-plan <file> <fingerprint>`.
const PLAN_ARG: &str = "--firewall-plan";
/// Takes DCMM's rules away, with Windows' question; for the uninstaller.
const OPEN_ALL_ARG: &str = "--firewall-open-all";

/// Whether this PC has the firewall that DCMM can set.
pub const SUPPORTED: bool = cfg!(windows);

/// Why the rules were not changed.
#[derive(Debug)]
pub enum Refused {
    /// The player said No to Windows' question.
    #[cfg_attr(not(windows), allow(dead_code))]
    SaidNo,
    Failed(String),
}

/// When DCMM was started for the firewall alone: does that and gives the
/// exit code. `None` for a normal start.
pub fn helper(args: &[String]) -> Option<i32> {
    match args {
        [arg, file, print] if arg == PLAN_ARG => Some(carry_out(Path::new(file), print)),
        [arg] if arg == OPEN_ALL_ARG => Some(open_all()),
        _ => None,
    }
}

/// The helper's exit codes. From 11 on they say how many rules Windows
/// refused, counted from 10.
const BAD_PLAN: i32 = 2;
const NO_NETSH: i32 = 3;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::services::windows::{run_as_admin, SAID_NO};
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::Duration;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    const POLICY: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// For the helper's work, after the player's answer.
    const PATIENCE: Duration = Duration::from_secs(120);
    const MAX_PLAN: u64 = 1024 * 1024;
    const REFUSED: i32 = 10;

    pub fn rules() -> Vec<Rule> {
        let key = match RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"{POLICY}\FirewallRules")) {
            Ok(key) => key,
            Err(e) => {
                log::warn!("firewall: the rules could not be read: {e}");
                return Vec::new();
            }
        };
        key.enum_values()
            .flatten()
            .filter(|(_, value)| value.vtype == winreg::enums::RegType::REG_SZ)
            .filter_map(|(name, _)| key.get_value::<String, _>(name).ok())
            .filter_map(|text| dcmm_core::relays::read_rule(&text))
            .collect()
    }

    pub fn off() -> Vec<&'static str> {
        let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
        let service = machine.open_subkey(r"SYSTEM\CurrentControlSet\Services\MpsSvc").and_then(|k| k.get_value::<u32, _>("Start"));
        let service = service.inspect_err(|e| log::warn!("firewall: whether its service is on is not known: {e}")).ok();
        if service == Some(4) {
            return vec!["all"];
        }
        // What an organisation has set counts before what the PC says.
        let on = |profile: &str| {
            [r"SOFTWARE\Policies\Microsoft\WindowsFirewall", POLICY]
                .iter()
                .find_map(|place| machine.open_subkey(format!(r"{place}\{profile}")).and_then(|k| k.get_value::<u32, _>("EnableFirewall")).ok())
                .is_none_or(|on| on != 0)
        };
        [("StandardProfile", "private"), ("PublicProfile", "public"), ("DomainProfile", "domain")].into_iter().filter(|(profile, _)| !on(profile)).map(|(_, name)| name).collect()
    }

    pub fn change(plan: &Plan, dir: &Path, window: isize) -> Result<(), Refused> {
        let failed = |what: &str, e: std::io::Error| Refused::Failed(format!("{what}: {e}"));
        let exe = std::env::current_exe().map_err(|e| failed("DCMM's own place is unknown", e))?;
        let file = dir.join("firewall-plan.json");
        let (text, print) = plan.write();
        std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&file, &text)).map_err(|e| failed("the plan could not be written", e))?;
        // A path on Windows has no quotation mark in it.
        let args = format!("{PLAN_ARG} \"{}\" {print}", file.display());
        log::info!("firewall: asking Windows for an administrator's rights: {} rule(s) to write, {} to delete", plan.block.len(), plan.delete.len() + plan.delete_blockers.len());
        for command in plan.commands() {
            log::debug!("firewall: netsh {}", command.args.join(" "));
        }
        let ended = std::thread::scope(|s| s.spawn(|| run_as_admin(&exe, &args, window, PATIENCE)).join()).unwrap_or_else(|_| Err(std::io::Error::other("the start panicked")));
        if let Err(e) = std::fs::remove_file(&file) {
            log::warn!("firewall: the plan could not be deleted: {e}");
        }
        match ended {
            Ok(0) => {
                log::info!("firewall: the helper is done");
                Ok(())
            }
            Ok(code) => {
                let why = match code as i32 {
                    BAD_PLAN => "the plan did not reach it".to_string(),
                    NO_NETSH => "Windows' tool for the firewall (netsh) could not be started".to_string(),
                    n if n > REFUSED => format!("Windows refused {} of the rules", n - REFUSED),
                    n => format!("it ended with the code {n:#x}"),
                };
                log::error!("firewall: the helper failed ({code}): {why}");
                Err(Refused::Failed(why))
            }
            Err(e) if e.raw_os_error() == Some(SAID_NO) => {
                log::info!("firewall: no rights were given");
                Err(Refused::SaidNo)
            }
            Err(e) => {
                log::error!("firewall: the helper could not be started: {e}");
                Err(failed("Windows did not start DCMM's helper", e))
            }
        }
    }

    /// `netsh`, from where Windows is by the registry: a variable of the
    /// user's could name another folder.
    fn netsh() -> Option<PathBuf> {
        let root: String = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").and_then(|k| k.get_value("SystemRoot")).ok()?;
        Some(Path::new(&root).join("System32").join("netsh.exe")).filter(|p| p.is_absolute() && p.is_file())
    }

    pub fn carry_out(file: &Path, print: &str) -> i32 {
        let small = std::fs::metadata(file).is_ok_and(|m| m.len() <= MAX_PLAN);
        // quiet: this runs as a program of its own without a log; its exit code tells.
        let plan = small.then(|| std::fs::read_to_string(file).ok()).flatten().and_then(|text| Plan::read(&text, print).ok());
        let Some(plan) = plan else {
            return BAD_PLAN;
        };
        let Some(netsh) = netsh() else {
            return NO_NETSH;
        };
        let mut refused = 0;
        for command in plan.commands() {
            let ended = Command::new(&netsh).args(&command.args).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            match ended {
                Ok(status) if status.success() || command.may_fail => {}
                Ok(_) => refused += 1,
                Err(_) => return NO_NETSH,
            }
        }
        if refused == 0 {
            0
        } else {
            REFUSED + refused
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn rules() -> Vec<Rule> {
        Vec::new()
    }

    pub fn off() -> Vec<&'static str> {
        Vec::new()
    }

    pub fn change(_: &Plan, _: &Path, _: isize) -> Result<(), Refused> {
        Err(Refused::Failed("this works with Windows' firewall only".into()))
    }

    pub fn carry_out(_: &Path, _: &str) -> i32 {
        NO_NETSH
    }
}

/// The rules that block a place: DCMM's and the Deadlock Server Blocker's.
pub fn rules() -> Vec<Rule> {
    imp::rules()
}

/// The kinds of networks for which Windows' firewall is off: `private`,
/// `public`, `domain`, or `all` when it does not run.
pub fn off() -> Vec<&'static str> {
    imp::off()
}

/// Has the plan carried out by a copy of DCMM with an administrator's rights.
/// Blocks while Windows asks. `dir` takes the plan for that time.
pub fn change(plan: &Plan, dir: &Path, window: isize) -> Result<(), Refused> {
    imp::change(plan, dir, window)
}

fn carry_out(file: &Path, print: &str) -> i32 {
    imp::carry_out(file, print)
}

/// For the uninstaller, before DCMM is gone.
fn open_all() -> i32 {
    match Plan::nothing_blocked(&rules()) {
        Ok(None) => 0,
        Ok(Some(plan)) => i32::from(change(&plan, &std::env::temp_dir(), 0).is_err()),
        Err(_) => BAD_PLAN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_firewalls_own_arguments_make_a_helper() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(helper(&args(&[])), None);
        assert_eq!(helper(&args(&["dcmm:https://gamebanana.com/mmdl/1,Mod,2,vpk"])), None);
        assert_eq!(helper(&args(&[PLAN_ARG])), None, "without a plan it is a normal start");
        assert_ne!(helper(&args(&[PLAN_ARG, "/nowhere/plan.json", "00"])), Some(0));
    }
}
