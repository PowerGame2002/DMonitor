//! Start DMonitor when the user signs in.
//!
//! - Windows: a Task Scheduler task when DMonitor runs as administrator, so it starts elevated
//!   without a UAC prompt at every sign-in; otherwise the per-user Run key (Startup apps).
//! - macOS: a LaunchAgent in ~/Library/LaunchAgents.
//! - Linux: an XDG autostart entry in ~/.config/autostart.
//!
//! Every entry starts DMonitor with `--autostart`, which may start it minimized.

/// Command-line switch the sign-in entry passes.
pub const ARG: &str = "--autostart";

/// Is DMonitor set to start at sign-in (by any of the ways above)?
pub fn is_enabled() -> bool {
    imp::is_enabled()
}

/// Turn starting at sign-in on or off. On Windows `elevated` picks the Task Scheduler task
/// (needs DMonitor to run as administrator now) instead of the Run key.
pub fn set(on: bool, elevated: bool) -> Result<(), String> {
    imp::set(on, elevated)
}

/// Escape text for XML (task definition, plist).
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Output, Stdio};
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};

    const TASK: &str = "DMonitor";
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "DMonitor";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn schtasks(args: &[&str]) -> std::io::Result<Output> {
        let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
        Command::new(root.join("System32").join("schtasks.exe")).args(args).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW).output()
    }

    fn task_exists() -> bool {
        schtasks(&["/Query", "/TN", TASK]).map(|o| o.status.success()).unwrap_or(false)
    }

    fn run_value() -> Option<String> {
        let (sk, vn) = (HSTRING::from(RUN_KEY), HSTRING::from(VALUE));
        let mut size: u32 = 0;
        unsafe {
            if RegGetValueW(HKEY_CURRENT_USER, &sk, &vn, RRF_RT_REG_SZ, None, None, Some(&mut size)).0 != 0 || size == 0 {
                return None;
            }
            let mut buf = vec![0u16; size as usize / 2 + 1];
            if RegGetValueW(HKEY_CURRENT_USER, &sk, &vn, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).0 != 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string())
        }
    }

    pub fn is_enabled() -> bool {
        run_value().is_some() || task_exists()
    }

    fn set_run_value(on: bool) -> Result<(), String> {
        let (sk, vn) = (HSTRING::from(RUN_KEY), HSTRING::from(VALUE));
        unsafe {
            if !on {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &sk, &vn);
                return Ok(());
            }
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd: Vec<u16> = format!("\"{}\" {}", exe.display(), super::ARG).encode_utf16().chain(std::iter::once(0)).collect();
            let r = RegSetKeyValueW(HKEY_CURRENT_USER, &sk, &vn, REG_SZ.0, Some(cmd.as_ptr() as *const _), (cmd.len() * 2) as u32);
            if r.0 != 0 {
                return Err(std::io::Error::from_raw_os_error(r.0 as i32).to_string());
            }
        }
        Ok(())
    }

    fn delete_task() -> Result<(), String> {
        if !task_exists() {
            return Ok(());
        }
        let o = schtasks(&["/Delete", "/TN", TASK, "/F"]).map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(())
        } else {
            Err(crate::i18n::t("Removing the startup task needs administrator rights.").into())
        }
    }

    fn create_task() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let dir = exe.parent().map(|d| d.display().to_string()).unwrap_or_default();
        let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
            (Ok(d), Ok(u)) if !d.is_empty() => format!("{}\\{}", d, u),
            (_, Ok(u)) => u,
            _ => return Err("unknown user".into()),
        };
        let xml = super::task_xml(&exe.display().to_string(), &dir, &user);
        register(TASK, &xml).map_err(|_| crate::i18n::t("Creating the startup task needs administrator rights: start DMonitor as administrator, or turn off “Always start as administrator”.").into())
    }

    /// Register a task from its XML definition (schtasks reads it from a UTF-16 file).
    pub(super) fn register(name: &str, xml: &str) -> Result<(), String> {
        let path = std::env::temp_dir().join(format!("dmonitor-autostart-{}.xml", std::process::id()));
        let bytes: Vec<u8> = std::iter::once(0xFEFFu16).chain(xml.encode_utf16()).flat_map(|c| c.to_le_bytes()).collect();
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        let out = schtasks(&["/Create", "/TN", name, "/XML", &path.display().to_string(), "/F"]);
        let _ = std::fs::remove_file(&path);
        let o = out.map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
        }
    }

    #[cfg(test)]
    pub(super) fn query_delete(name: &str) -> (bool, bool) {
        let q = schtasks(&["/Query", "/TN", name]).map(|o| o.status.success()).unwrap_or(false);
        let d = schtasks(&["/Delete", "/TN", name, "/F"]).map(|o| o.status.success()).unwrap_or(false);
        (q, d)
    }

    pub fn set(on: bool, elevated: bool) -> Result<(), String> {
        if !on {
            set_run_value(false)?;
            return delete_task();
        }
        if elevated {
            create_task()?;
            set_run_value(false)
        } else {
            set_run_value(true)?;
            delete_task()
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    const LABEL: &str = "io.github.tothdavid201.dmonitor";

    fn plist() -> Option<std::path::PathBuf> {
        std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/LaunchAgents").join(format!("{}.plist", LABEL)))
    }

    pub fn is_enabled() -> bool {
        plist().is_some_and(|p| p.exists())
    }

    pub fn set(on: bool, _elevated: bool) -> Result<(), String> {
        let path = plist().ok_or("no home folder")?;
        if !on {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_s = exe.display().to_string();
        // An app started from Downloads runs from a random read-only copy (App Translocation),
        // which is gone at the next sign-in.
        if exe_s.contains("/AppTranslocation/") {
            return Err(crate::i18n::t("Move DMonitor.app to the Applications folder first, then turn this on again.").into());
        }
        // Inside DMonitor.app: let LaunchServices open the bundle in the background.
        let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(|p| p.display().to_string());
        let args: Vec<String> = match bundle {
            Some(app) => vec!["/usr/bin/open".into(), "-g".into(), app, "--args".into(), super::ARG.into()],
            None => vec![exe_s, super::ARG.into()],
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, super::launch_agent(LABEL, &args)).map_err(|e| e.to_string())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    fn entry() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
        Some(base.join("autostart").join("dmonitor.desktop"))
    }

    pub fn is_enabled() -> bool {
        entry().is_some_and(|p| p.exists())
    }

    pub fn set(on: bool, _elevated: bool) -> Result<(), String> {
        let path = entry().ok_or("no home folder")?;
        if !on {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, super::desktop_entry(&exe.display().to_string())).map_err(|e| e.to_string())
    }
}

/// Task Scheduler definition: at this user's sign-in, run DMonitor with the highest rights the
/// user has (administrator, no UAC prompt), on battery too, with no time limit, at normal priority.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn task_xml(exe: &str, dir: &str, user: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts DMonitor when you sign in (set in DMonitor's settings).</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
      <Delay>PT5S</Delay>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>{arg}</Arguments>
      <WorkingDirectory>{dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#,
        user = xml(user),
        exe = xml(exe),
        dir = xml(dir),
        arg = ARG
    )
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn launch_agent(label: &str, args: &[String]) -> String {
    let args: String = args.iter().map(|a| format!("    <string>{}</string>\n", xml(a))).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{}</string>
  <key>ProgramArguments</key>
  <array>
{}  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>LimitLoadToSessionType</key>
  <string>Aqua</string>
</dict>
</plist>
"#,
        xml(label),
        args
    )
}

/// XDG autostart entry. The path is quoted as the Desktop Entry spec asks.
#[cfg_attr(not(any(all(unix, not(target_os = "macos")), test)), allow(dead_code))]
fn desktop_entry(exe: &str) -> String {
    let quoted: String = exe.chars().flat_map(|c| if matches!(c, '"' | '`' | '$' | '\\') { vec!['\\', c] } else { vec![c] }).collect();
    format!(
        "[Desktop Entry]\nType=Application\nName=DMonitor\nComment=Hardware sensors\nExec=\"{}\" {}\nIcon=dmonitor\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        quoted, ARG
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_definition_is_escaped_and_complete() {
        let x = task_xml(r"C:\Apps & Tools\DMonitor.exe", r"C:\Apps & Tools", r"PC\user");
        assert!(x.contains(r"<Command>C:\Apps &amp; Tools\DMonitor.exe</Command>"));
        assert!(x.contains("<Arguments>--autostart</Arguments>"));
        assert!(x.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(x.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert_eq!(x.matches(r"<UserId>PC\user</UserId>").count(), 2);
    }

    #[test]
    fn launch_agent_lists_the_arguments() {
        let p = launch_agent("x.y", &["/usr/bin/open".into(), "-g".into(), "/Applications/DMonitor.app".into(), "--args".into(), ARG.into()]);
        assert!(p.contains("<string>/Applications/DMonitor.app</string>"));
        assert!(p.contains("<key>RunAtLoad</key>\n  <true/>"));
        assert!(p.contains("<string>--autostart</string>"));
    }

    #[test]
    fn desktop_entry_quotes_the_path() {
        let d = desktop_entry("/home/a b/$x/dmonitor");
        assert!(d.contains("Exec=\"/home/a b/\\$x/dmonitor\" --autostart\n"));
        assert!(d.starts_with("[Desktop Entry]\nType=Application\n"));
    }
}
