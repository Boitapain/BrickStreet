//! The OS scheduled task that runs `brickstreet collect` every day.
//!
//! macOS is supported now, with a **launchd user agent**: a small XML file in
//! `~/Library/LaunchAgents` that tells launchd to start the command every day
//! at a fixed time. launchd keeps running it while the screen is locked; if the
//! Mac was asleep at that time, launchd starts it when the Mac wakes up.
//!
//! Windows (Task Scheduler) and Linux (systemd user timer) come in sprint 2.
//!
//! Everything that touches the system goes through [`Launcher`], so tests use
//! a temporary folder and a fake launcher: they never install a real task.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::CollectError;

/// The launchd label, also the plist file name.
pub const LABEL: &str = "io.github.brickstreet.collect";

/// What to run, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyJob {
    /// Absolute path of the `brickstreet` binary.
    pub program: PathBuf,
    /// BrickStreet's data folder: the task uses the same database as the user.
    pub data_dir: PathBuf,
    /// Local time of the daily run.
    pub hour: u8,
    pub minute: u8,
}

impl DailyJob {
    /// Where the task writes its output, to read when something goes wrong.
    pub fn log_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    /// The launchd plist (XML) for this job.
    pub fn launchd_plist(&self) -> String {
        let program = xml_escape(&self.program.to_string_lossy());
        let data_dir = xml_escape(&self.data_dir.to_string_lossy());
        let log_dir = self.log_dir();
        let stdout = xml_escape(&log_dir.join("collect.log").to_string_lossy());
        let stderr = xml_escape(&log_dir.join("collect.err.log").to_string_lossy());
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{program}</string>
        <string>collect</string>
    </array>
    <key>EnvironmentVariables</key>
    <dict>
        <key>BRICKSTREET_DATA_DIR</key>
        <string>{data_dir}</string>
    </dict>
    <key>StartCalendarInterval</key>
    <dict>
        <key>Hour</key>
        <integer>{hour}</integer>
        <key>Minute</key>
        <integer>{minute}</integer>
    </dict>
    <key>RunAtLoad</key>
    <false/>
    <key>ProcessType</key>
    <string>Background</string>
    <key>StandardOutPath</key>
    <string>{stdout}</string>
    <key>StandardErrorPath</key>
    <string>{stderr}</string>
</dict>
</plist>
"#,
            hour = self.hour,
            minute = self.minute,
        )
    }
}

/// Loads and unloads launchd jobs. The real one calls `launchctl`; tests use a fake.
pub trait Launcher {
    /// Starts managing the job described by the plist file.
    fn load(&self, plist: &Path) -> Result<(), CollectError>;
    /// Stops managing the job (no error if it was not loaded).
    fn unload(&self, label: &str) -> Result<(), CollectError>;
    /// Whether launchd currently knows the job.
    fn is_loaded(&self, label: &str) -> bool;
}

/// The real launcher: `launchctl` in the user's GUI session (`gui/<uid>`).
pub struct Launchctl;

impl Launchctl {
    fn domain() -> Result<String, CollectError> {
        let output = Command::new("id")
            .arg("-u")
            .output()
            .map_err(|e| CollectError::Schedule(format!("cannot read the user id: {e}")))?;
        let uid = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if uid.is_empty() {
            return Err(CollectError::Schedule("cannot read the user id".into()));
        }
        Ok(format!("gui/{uid}"))
    }

    fn launchctl(args: &[&str]) -> Result<std::process::Output, CollectError> {
        Command::new("launchctl")
            .args(args)
            .output()
            .map_err(|e| CollectError::Schedule(format!("cannot run launchctl: {e}")))
    }
}

impl Launcher for Launchctl {
    fn load(&self, plist: &Path) -> Result<(), CollectError> {
        let domain = Self::domain()?;
        let output = Self::launchctl(&["bootstrap", &domain, &plist.to_string_lossy()])?;
        if output.status.success() {
            Ok(())
        } else {
            Err(CollectError::Schedule(format!(
                "launchctl bootstrap failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )))
        }
    }

    fn unload(&self, label: &str) -> Result<(), CollectError> {
        let domain = Self::domain()?;
        // Fails when the job is not loaded, which is fine here.
        let _ = Self::launchctl(&["bootout", &format!("{domain}/{label}")])?;
        Ok(())
    }

    fn is_loaded(&self, label: &str) -> bool {
        let Ok(domain) = Self::domain() else {
            return false;
        };
        Self::launchctl(&["print", &format!("{domain}/{label}")])
            .map(|output| output.status.success())
            .unwrap_or(false)
    }
}

/// `~/Library/LaunchAgents`, where user agents live.
pub fn default_agents_dir() -> Result<PathBuf, CollectError> {
    let home =
        std::env::var_os("HOME").ok_or_else(|| CollectError::Schedule("HOME is not set".into()))?;
    Ok(PathBuf::from(home).join("Library").join("LaunchAgents"))
}

/// The plist path for [`LABEL`] inside `agents_dir`.
pub fn plist_path(agents_dir: &Path) -> PathBuf {
    agents_dir.join(format!("{LABEL}.plist"))
}

/// Writes the plist and loads it. Re-installing replaces the previous task.
pub fn install(
    job: &DailyJob,
    agents_dir: &Path,
    launcher: &dyn Launcher,
) -> Result<PathBuf, CollectError> {
    if !job.program.is_absolute() {
        return Err(CollectError::Schedule(
            "the brickstreet path must be absolute".into(),
        ));
    }
    let io = |what: &str, e: std::io::Error| CollectError::Schedule(format!("{what}: {e}"));
    fs::create_dir_all(agents_dir).map_err(|e| io("cannot create the LaunchAgents folder", e))?;
    fs::create_dir_all(job.log_dir()).map_err(|e| io("cannot create the logs folder", e))?;

    let path = plist_path(agents_dir);
    // Unload first so a new time or binary path takes effect.
    launcher.unload(LABEL)?;
    fs::write(&path, job.launchd_plist()).map_err(|e| io("cannot write the plist", e))?;
    launcher.load(&path)?;
    Ok(path)
}

/// Unloads the task and deletes its plist. Returns `false` if nothing was installed.
pub fn uninstall(agents_dir: &Path, launcher: &dyn Launcher) -> Result<bool, CollectError> {
    let path = plist_path(agents_dir);
    launcher.unload(LABEL)?;
    if path.exists() {
        fs::remove_file(&path).map_err(|e| {
            CollectError::Schedule(format!("cannot delete {}: {e}", path.display()))
        })?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Whether the task file exists and launchd knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleState {
    pub installed: bool,
    pub loaded: bool,
}

pub fn state(agents_dir: &Path, launcher: &dyn Launcher) -> ScheduleState {
    ScheduleState {
        installed: plist_path(agents_dir).exists(),
        loaded: launcher.is_loaded(LABEL),
    }
}

/// Escapes the five XML special characters (paths may contain `&`).
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records what would have been sent to launchctl.
    #[derive(Default)]
    struct FakeLauncher {
        calls: RefCell<Vec<String>>,
        loaded: RefCell<bool>,
    }

    impl Launcher for FakeLauncher {
        fn load(&self, plist: &Path) -> Result<(), CollectError> {
            self.calls
                .borrow_mut()
                .push(format!("load {}", plist.display()));
            *self.loaded.borrow_mut() = true;
            Ok(())
        }
        fn unload(&self, label: &str) -> Result<(), CollectError> {
            self.calls.borrow_mut().push(format!("unload {label}"));
            *self.loaded.borrow_mut() = false;
            Ok(())
        }
        fn is_loaded(&self, _label: &str) -> bool {
            *self.loaded.borrow()
        }
    }

    fn job(dir: &Path) -> DailyJob {
        DailyJob {
            // Built from the temp dir so it is absolute on every OS
            // (`/Applications/...` has no drive letter, so it is relative on Windows).
            program: dir.join("Brick & Street").join("brickstreet"),
            data_dir: dir.join("data"),
            hour: 9,
            minute: 5,
        }
    }

    #[test]
    fn plist_runs_collect_daily_with_escaped_paths() {
        let dir = tempfile::tempdir().unwrap();
        let plist = job(dir.path()).launchd_plist();
        assert!(plist.contains("<string>io.github.brickstreet.collect</string>"));
        assert!(plist.contains("Brick &amp; Street"));
        assert!(!plist.contains("Brick & Street"), "& must be escaped");
        assert!(plist.contains("<string>collect</string>"));
        assert!(plist.contains("<key>Hour</key>\n        <integer>9</integer>"));
        assert!(plist.contains("<key>Minute</key>\n        <integer>5</integer>"));
        assert!(plist.contains("BRICKSTREET_DATA_DIR"));
        assert!(plist.contains("collect.err.log"));
    }

    #[test]
    fn install_then_uninstall_in_a_temp_folder() {
        let dir = tempfile::tempdir().unwrap();
        let agents = dir.path().join("LaunchAgents");
        let launcher = FakeLauncher::default();

        let path = install(&job(dir.path()), &agents, &launcher).unwrap();
        assert!(path.exists());
        assert!(job(dir.path()).log_dir().exists());
        assert_eq!(
            state(&agents, &launcher),
            ScheduleState {
                installed: true,
                loaded: true
            }
        );

        assert!(uninstall(&agents, &launcher).unwrap());
        assert!(!path.exists());
        assert_eq!(
            state(&agents, &launcher),
            ScheduleState {
                installed: false,
                loaded: false
            }
        );
        assert!(
            !uninstall(&agents, &launcher).unwrap(),
            "second uninstall finds nothing"
        );

        let calls = launcher.calls.borrow();
        assert_eq!(calls[0], "unload io.github.brickstreet.collect");
        assert!(calls[1].starts_with("load "));
    }

    #[test]
    fn relative_program_path_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = job(dir.path());
        job.program = PathBuf::from("brickstreet");
        assert!(install(&job, dir.path(), &FakeLauncher::default()).is_err());
    }
}
