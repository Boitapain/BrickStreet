//! The OS scheduled task that runs `brickstreet collect` every day.
//!
//! Each system has its own built-in scheduler. BrickStreet writes one small
//! text file for it and asks it to load that file:
//!
//! | System | Scheduler | File | Missed run (computer off or asleep) |
//! |---|---|---|---|
//! | macOS | launchd user agent | `~/Library/LaunchAgents/io.github.brickstreet.collect.plist` | run at wake-up |
//! | Linux | systemd user timer | `~/.config/systemd/user/brickstreet-collect.{service,timer}` | `Persistent=true`: run at next start |
//! | Windows | Task Scheduler | task `BrickStreet\Collect`, defined by an XML file | `StartWhenAvailable`: run as soon as possible |
//!
//! The task runs as the user, only while the user's session exists, because
//! it reads API keys from the user's keychain.
//!
//! Every system command goes through [`Runner`], so tests use a fake runner
//! and a temporary folder: they never install a real task.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::CollectError;

/// Name of the task in every scheduler.
pub const LABEL: &str = "io.github.brickstreet.collect";
/// systemd unit base name (unit names do not allow every character of [`LABEL`]).
pub const SYSTEMD_UNIT: &str = "brickstreet-collect";
/// Task Scheduler path: folder `BrickStreet`, task `Collect`.
pub const WINDOWS_TASK: &str = "BrickStreet\\Collect";

/// The systems BrickStreet can schedule on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Linux,
    Windows,
}

impl Platform {
    /// The system this binary was built for, if supported.
    pub fn current() -> Option<Platform> {
        if cfg!(target_os = "macos") {
            Some(Platform::MacOs)
        } else if cfg!(target_os = "linux") {
            Some(Platform::Linux)
        } else if cfg!(target_os = "windows") {
            Some(Platform::Windows)
        } else {
            None
        }
    }

    /// The scheduler's name, for people.
    pub fn scheduler_name(self) -> &'static str {
        match self {
            Platform::MacOs => "launchd",
            Platform::Linux => "systemd (user timer)",
            Platform::Windows => "Task Scheduler",
        }
    }
}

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
    /// Where the task writes its output (macOS and Linux), to read when something goes wrong.
    pub fn log_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    /// The launchd plist (XML) for macOS.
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

    /// The systemd service for Linux: what to run.
    pub fn systemd_service(&self) -> String {
        format!(
            "[Unit]\n\
             Description=BrickStreet daily price collection\n\
             \n\
             [Service]\n\
             Type=oneshot\n\
             Environment={env}\n\
             ExecStart={program} collect\n\
             StandardOutput=append:{stdout}\n\
             StandardError=append:{stderr}\n",
            env = systemd_quote(&format!("BRICKSTREET_DATA_DIR={}", self.data_dir.display())),
            program = systemd_quote(&self.program.to_string_lossy()),
            stdout = self.log_dir().join("collect.log").display(),
            stderr = self.log_dir().join("collect.err.log").display(),
        )
    }

    /// The systemd timer for Linux: when to run. `Persistent=true` runs a
    /// missed day at the next start, so a computer that was off catches up.
    pub fn systemd_timer(&self) -> String {
        format!(
            "[Unit]\n\
             Description=Run BrickStreet daily price collection every day\n\
             \n\
             [Timer]\n\
             OnCalendar=*-*-* {hour:02}:{minute:02}:00\n\
             Persistent=true\n\
             \n\
             [Install]\n\
             WantedBy=timers.target\n",
            hour = self.hour,
            minute = self.minute,
        )
    }

    /// The Task Scheduler definition for Windows.
    ///
    /// - `InteractiveToken`: runs as the user, in the user's session, so the
    ///   Windows Credential Manager (API keys) is reachable; no password stored.
    /// - `StartWhenAvailable`: a run missed while the PC was off happens as
    ///   soon as possible afterwards.
    /// - Runs on battery too: one collection is a few seconds of network.
    ///
    /// The task cannot set environment variables, so it uses the default data
    /// folder; [`Scheduler::install`] refuses a custom one on Windows.
    pub fn windows_task_xml(&self) -> String {
        let program = xml_escape(&self.program.to_string_lossy());
        format!(
            r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>BrickStreet daily price collection</Description>
  </RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>2026-01-01T{hour:02}:{minute:02}:00</StartBoundary>
      <ScheduleByDay>
        <DaysInterval>1</DaysInterval>
      </ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <StartWhenAvailable>true</StartWhenAvailable>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT1H</ExecutionTimeLimit>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
      <Arguments>collect</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
            hour = self.hour,
            minute = self.minute,
        )
    }
}

/// The result of a system command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs system commands (`launchctl`, `systemctl`, `schtasks`). The real one
/// starts processes; tests use a fake that records the calls.
pub trait Runner {
    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, CollectError>;
}

/// The real runner.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, CollectError> {
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| CollectError::Schedule(format!("cannot run {program}: {e}")))?;
        Ok(CommandOutput {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        })
    }
}

/// Whether the task file exists and the scheduler knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleState {
    pub installed: bool,
    pub loaded: bool,
}

/// Installs, removes and inspects the daily task on one platform.
pub struct Scheduler<'a> {
    pub platform: Platform,
    /// Where the task files go (see [`Scheduler::for_current_os`]).
    pub dir: PathBuf,
    runner: &'a dyn Runner,
}

impl<'a> Scheduler<'a> {
    /// A scheduler writing its files in `dir`. Tests pass a temporary folder.
    pub fn new(platform: Platform, dir: PathBuf, runner: &'a dyn Runner) -> Self {
        Scheduler {
            platform,
            dir,
            runner,
        }
    }

    /// The scheduler of this system, with its usual folder.
    /// On Windows the XML file is kept in `data_dir/schedule` for inspection.
    pub fn for_current_os(data_dir: &Path, runner: &'a dyn Runner) -> Result<Self, CollectError> {
        let platform = Platform::current().ok_or_else(|| {
            CollectError::Schedule("scheduling is not supported on this system".into())
        })?;
        let dir = match platform {
            Platform::MacOs => home()?.join("Library").join("LaunchAgents"),
            Platform::Linux => {
                match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
                    Some(config) => PathBuf::from(config).join("systemd").join("user"),
                    None => home()?.join(".config").join("systemd").join("user"),
                }
            }
            Platform::Windows => data_dir.join("schedule"),
        };
        Ok(Scheduler::new(platform, dir, runner))
    }

    /// The files [`install`](Self::install) writes.
    pub fn files(&self) -> Vec<PathBuf> {
        match self.platform {
            Platform::MacOs => vec![self.dir.join(format!("{LABEL}.plist"))],
            Platform::Linux => vec![
                self.dir.join(format!("{SYSTEMD_UNIT}.service")),
                self.dir.join(format!("{SYSTEMD_UNIT}.timer")),
            ],
            Platform::Windows => vec![self.dir.join("brickstreet-collect.xml")],
        }
    }

    /// Writes the task files and loads them. Re-installing replaces the task.
    ///
    /// `default_data_dir` matters on Windows only: the task cannot carry
    /// environment variables, so it always uses the default folder.
    pub fn install(&self, job: &DailyJob, default_data_dir: &Path) -> Result<(), CollectError> {
        if !job.program.is_absolute() {
            return Err(CollectError::Schedule(
                "the brickstreet path must be absolute".into(),
            ));
        }
        if self.platform == Platform::Windows && job.data_dir != default_data_dir {
            return Err(CollectError::Schedule(format!(
                "on Windows the daily task uses the default data folder ({}); \
                 unset BRICKSTREET_DATA_DIR to install it",
                default_data_dir.display()
            )));
        }
        create_dir(&self.dir)?;
        if self.platform != Platform::Windows {
            create_dir(&job.log_dir())?;
        }
        // Remove the old task first, so a new time or binary path takes effect.
        self.unload()?;

        let files = self.files();
        match self.platform {
            Platform::MacOs => {
                write(&files[0], job.launchd_plist().as_bytes())?;
                let domain = self.gui_domain()?;
                self.check("launchctl", &["bootstrap", &domain, &path_arg(&files[0])])?;
            }
            Platform::Linux => {
                write(&files[0], job.systemd_service().as_bytes())?;
                write(&files[1], job.systemd_timer().as_bytes())?;
                self.check("systemctl", &["--user", "daemon-reload"])?;
                let timer = format!("{SYSTEMD_UNIT}.timer");
                self.check("systemctl", &["--user", "enable", "--now", &timer])?;
            }
            Platform::Windows => {
                // schtasks expects the XML file in UTF-16 with a byte-order mark.
                write(&files[0], &utf16_with_bom(&job.windows_task_xml()))?;
                let xml = path_arg(&files[0]);
                self.check(
                    "schtasks",
                    &["/Create", "/TN", WINDOWS_TASK, "/XML", &xml, "/F"],
                )?;
            }
        }
        Ok(())
    }

    /// Unloads the task and deletes its files. Returns `false` if nothing was installed.
    pub fn uninstall(&self) -> Result<bool, CollectError> {
        let was_loaded = self.is_loaded();
        self.unload()?;
        let mut removed = false;
        for file in self.files() {
            if file.exists() {
                fs::remove_file(&file).map_err(|e| {
                    CollectError::Schedule(format!("cannot delete {}: {e}", file.display()))
                })?;
                removed = true;
            }
        }
        if removed && self.platform == Platform::Linux {
            // Forget the deleted unit files.
            self.runner.run("systemctl", &["--user", "daemon-reload"])?;
        }
        Ok(removed || was_loaded)
    }

    pub fn state(&self) -> ScheduleState {
        ScheduleState {
            installed: self.files().iter().all(|file| file.exists()),
            loaded: self.is_loaded(),
        }
    }

    /// Whether the scheduler currently knows the task.
    fn is_loaded(&self) -> bool {
        let answer = match self.platform {
            Platform::MacOs => match self.gui_domain() {
                Ok(domain) => self
                    .runner
                    .run("launchctl", &["print", &format!("{domain}/{LABEL}")]),
                Err(_) => return false,
            },
            Platform::Linux => {
                let timer = format!("{SYSTEMD_UNIT}.timer");
                self.runner
                    .run("systemctl", &["--user", "is-enabled", "--quiet", &timer])
            }
            Platform::Windows => self
                .runner
                .run("schtasks", &["/Query", "/TN", WINDOWS_TASK]),
        };
        answer.map(|output| output.success).unwrap_or(false)
    }

    /// Stops the task. Failures are ignored: the task may not exist.
    fn unload(&self) -> Result<(), CollectError> {
        match self.platform {
            Platform::MacOs => {
                let domain = self.gui_domain()?;
                self.runner
                    .run("launchctl", &["bootout", &format!("{domain}/{LABEL}")])?;
            }
            Platform::Linux => {
                let timer = format!("{SYSTEMD_UNIT}.timer");
                self.runner
                    .run("systemctl", &["--user", "disable", "--now", &timer])?;
            }
            Platform::Windows => {
                self.runner
                    .run("schtasks", &["/Delete", "/TN", WINDOWS_TASK, "/F"])?;
            }
        }
        Ok(())
    }

    /// The launchd domain of the logged-in user, `gui/<uid>`.
    fn gui_domain(&self) -> Result<String, CollectError> {
        let output = self.runner.run("id", &["-u"])?;
        if !output.success || output.stdout.is_empty() {
            return Err(CollectError::Schedule("cannot read the user id".into()));
        }
        Ok(format!("gui/{}", output.stdout))
    }

    /// Runs a command that must succeed.
    fn check(&self, program: &str, args: &[&str]) -> Result<(), CollectError> {
        let output = self.runner.run(program, args)?;
        if output.success {
            Ok(())
        } else {
            Err(CollectError::Schedule(format!(
                "{program} {} failed: {}",
                args.first().copied().unwrap_or_default(),
                if output.stderr.is_empty() {
                    output.stdout
                } else {
                    output.stderr
                }
            )))
        }
    }
}

fn home() -> Result<PathBuf, CollectError> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| CollectError::Schedule("HOME is not set".into()))
}

fn create_dir(dir: &Path) -> Result<(), CollectError> {
    fs::create_dir_all(dir)
        .map_err(|e| CollectError::Schedule(format!("cannot create {}: {e}", dir.display())))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), CollectError> {
    fs::write(path, bytes)
        .map_err(|e| CollectError::Schedule(format!("cannot write {}: {e}", path.display())))
}

fn path_arg(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Escapes the five XML special characters (paths may contain `&`).
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Quotes a value for a systemd unit file, so paths with spaces stay one argument.
fn systemd_quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// UTF-16 little-endian bytes with a byte-order mark, as `schtasks /XML` expects.
fn utf16_with_bom(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the commands instead of running them. `loaded` simulates the
    /// scheduler's memory: install loads, uninstall unloads.
    #[derive(Default)]
    struct FakeRunner {
        calls: RefCell<Vec<String>>,
        loaded: RefCell<bool>,
    }

    impl Runner for FakeRunner {
        fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, CollectError> {
            let line = format!("{program} {}", args.join(" "));
            self.calls.borrow_mut().push(line.clone());
            let ok = |stdout: &str| CommandOutput {
                success: true,
                stdout: stdout.into(),
                stderr: String::new(),
            };
            let query = |loaded: bool| CommandOutput {
                success: loaded,
                stdout: String::new(),
                stderr: String::new(),
            };
            Ok(match program {
                "id" => ok("501"),
                _ if line.contains(" print ")
                    || line.contains("is-enabled")
                    || line.contains("/Query") =>
                {
                    query(*self.loaded.borrow())
                }
                _ => {
                    if line.contains("bootstrap")
                        || line.contains("enable --now")
                        || line.contains("/Create")
                    {
                        *self.loaded.borrow_mut() = true;
                    }
                    if line.contains("bootout")
                        || line.contains("disable")
                        || line.contains("/Delete")
                    {
                        *self.loaded.borrow_mut() = false;
                    }
                    ok("")
                }
            })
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
    }

    #[test]
    fn systemd_units_run_daily_and_catch_up() {
        let dir = tempfile::tempdir().unwrap();
        let job = job(dir.path());
        let timer = job.systemd_timer();
        assert!(timer.contains("OnCalendar=*-*-* 09:05:00"));
        assert!(timer.contains("Persistent=true"));
        let service = job.systemd_service();
        assert!(service.contains("Type=oneshot"));
        assert!(service.contains("brickstreet\" collect"), "{service}");
        assert!(service.contains("Environment=\"BRICKSTREET_DATA_DIR="));
    }

    #[test]
    fn windows_task_runs_as_the_user_and_catches_up() {
        let dir = tempfile::tempdir().unwrap();
        let xml = job(dir.path()).windows_task_xml();
        assert!(xml.contains("<StartBoundary>2026-01-01T09:05:00</StartBoundary>"));
        assert!(xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(xml.contains("<StartWhenAvailable>true</StartWhenAvailable>"));
        assert!(xml.contains("<Arguments>collect</Arguments>"));
        assert!(xml.contains("Brick &amp; Street"));
        let bytes = utf16_with_bom("<a>");
        assert_eq!(bytes, vec![0xFF, 0xFE, b'<', 0, b'a', 0, b'>', 0]);
    }

    /// Installs then uninstalls on `platform` in a temp folder; returns the commands sent.
    fn round_trip(platform: Platform) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::default();
        let job = job(dir.path());
        let scheduler = Scheduler::new(platform, dir.path().join("tasks"), &runner);

        scheduler.install(&job, &job.data_dir).unwrap();
        for file in scheduler.files() {
            assert!(file.exists(), "{} not written", file.display());
        }
        assert_eq!(
            scheduler.state(),
            ScheduleState {
                installed: true,
                loaded: true
            }
        );

        assert!(scheduler.uninstall().unwrap());
        assert_eq!(
            scheduler.state(),
            ScheduleState {
                installed: false,
                loaded: false
            }
        );
        assert!(
            !scheduler.uninstall().unwrap(),
            "second uninstall finds nothing"
        );
        runner.calls.take()
    }

    #[test]
    fn macos_install_uses_launchctl_in_the_user_session() {
        let calls = round_trip(Platform::MacOs);
        assert!(calls.contains(&"launchctl bootout gui/501/io.github.brickstreet.collect".into()));
        assert!(
            calls
                .iter()
                .any(|c| c.starts_with("launchctl bootstrap gui/501 "))
        );
    }

    #[test]
    fn linux_install_enables_the_user_timer() {
        let calls = round_trip(Platform::Linux);
        assert!(calls.contains(&"systemctl --user daemon-reload".into()));
        assert!(calls.contains(&"systemctl --user enable --now brickstreet-collect.timer".into()));
        assert!(calls.contains(&"systemctl --user disable --now brickstreet-collect.timer".into()));
        assert!(calls.iter().all(|c| !c.contains("sudo")), "user units only");
    }

    #[test]
    fn windows_install_creates_the_task_from_xml() {
        let calls = round_trip(Platform::Windows);
        assert!(
            calls
                .iter()
                .any(|c| c.starts_with("schtasks /Create /TN BrickStreet\\Collect /XML "))
        );
        assert!(calls.contains(&"schtasks /Delete /TN BrickStreet\\Collect /F".into()));
    }

    #[test]
    fn windows_refuses_a_custom_data_folder() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::default();
        let scheduler = Scheduler::new(Platform::Windows, dir.path().to_path_buf(), &runner);
        let error = scheduler
            .install(&job(dir.path()), &dir.path().join("elsewhere"))
            .unwrap_err();
        assert!(
            error.to_string().contains("BRICKSTREET_DATA_DIR"),
            "{error}"
        );
        assert!(runner.calls.borrow().is_empty(), "nothing was run");
    }

    #[test]
    fn relative_program_path_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = job(dir.path());
        job.program = PathBuf::from("brickstreet");
        let runner = FakeRunner::default();
        let scheduler = Scheduler::new(Platform::Linux, dir.path().to_path_buf(), &runner);
        assert!(scheduler.install(&job, &job.data_dir.clone()).is_err());
    }
}
