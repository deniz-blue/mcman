use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use sysinfo::{
    Pid, Process, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, Signal, System, UpdateKind,
};
use tokio::time::{sleep, Instant};

use crate::{Instance, MmcError};

const BETWEEN_LOOKS: Duration = Duration::from_millis(100);
const AFTER_FORCING: Duration = Duration::from_secs(5);
const MOST_CPU_SHARE_WHEN_IDLE: f64 = 0.05;
const MOST_BYTES_WRITTEN_WHEN_IDLE: u64 = 256 * 1024;
const NATIVES_ARGUMENT: &str = "-Djava.library.path=";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameProcess {
    pub pid: u32,
    pub started: SystemTime,
    start_time: u64,
}

#[derive(Debug)]
pub(crate) struct ResourceUse(HashMap<Pid, ProcessUse>);

#[derive(Clone, Copy, Debug, Default)]
struct ProcessUse {
    cpu_time: Duration,
    bytes_written: u64,
}

impl ResourceUse {
    pub fn shows_work_since(&self, earlier: &Self, time_between: Duration) -> bool {
        let mut cpu_time = Duration::ZERO;
        let mut bytes_written = 0;
        for (pid, now) in &self.0 {
            let before = earlier.0.get(pid).copied().unwrap_or_default();
            cpu_time += now.cpu_time.saturating_sub(before.cpu_time);
            bytes_written += now.bytes_written.saturating_sub(before.bytes_written);
        }

        cpu_time > time_between.mul_f64(MOST_CPU_SHARE_WHEN_IDLE)
            || bytes_written > MOST_BYTES_WRITTEN_WHEN_IDLE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    Normally,
    Forced,
}

impl Instance {
    pub fn running_game(&self) -> Result<Option<GameProcess>, MmcError> {
        let Ok(folder) = self.folder.canonicalize() else {
            return Ok(None);
        };
        let system = processes(ProcessesToUpdate::All, what_to_read())?;

        let game = system
            .processes()
            .values()
            .filter(|process| process.thread_kind().is_none())
            .filter(|process| is_java(process) && loads_natives_of(process.cmd(), &folder))
            .min_by_key(|process| process.start_time())
            .map(|process| GameProcess {
                pid: process.pid().as_u32(),
                started: UNIX_EPOCH + Duration::from_secs(process.start_time()),
                start_time: process.start_time(),
            });

        Ok(game)
    }
}

impl GameProcess {
    pub async fn stop(&self, patience: Duration) -> Result<Stopped, MmcError> {
        let Some(system) = self.look()? else {
            return Ok(Stopped::Normally);
        };
        if let Some(process) = system.process(self.id()) {
            ask_to_stop(process);
        }
        if self.ends_within(patience).await? {
            return Ok(Stopped::Normally);
        }

        if let Some(system) = self.look()? {
            if let Some(process) = system.process(self.id()) {
                process.kill();
            }
        }
        match self.ends_within(AFTER_FORCING).await? {
            true => Ok(Stopped::Forced),
            false => Err(MmcError::Stop { pid: self.pid }),
        }
    }

    fn id(&self) -> Pid {
        Pid::from_u32(self.pid)
    }

    fn look(&self) -> Result<Option<System>, MmcError> {
        let system = processes(ProcessesToUpdate::Some(&[self.id()]), what_to_read())?;
        let is_alive = system.process(self.id()).is_some_and(|process| {
            process.start_time() == self.start_time && process.status() != ProcessStatus::Zombie
        });

        Ok(is_alive.then_some(system))
    }

    async fn ends_within(&self, patience: Duration) -> Result<bool, MmcError> {
        let deadline = Instant::now() + patience;

        loop {
            if self.look()?.is_none() {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            sleep(BETWEEN_LOOKS).await;
        }
    }
}

pub(crate) fn resource_use_apart_from_games(
    is_launcher: impl Fn(&Process) -> bool,
) -> Result<Option<ResourceUse>, MmcError> {
    let wanted = what_to_read().with_cpu().with_disk_usage();
    let system = processes(ProcessesToUpdate::All, wanted)?;
    let running: Vec<&Process> = system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .filter(|process| process.status() != ProcessStatus::Zombie)
        .filter(|process| !(is_java(process) && natives_folders(process.cmd()).next().is_some()))
        .collect();
    let mut family: HashSet<Pid> = running
        .iter()
        .filter(|process| is_launcher(process))
        .map(|process| process.pid())
        .collect();
    if family.is_empty() {
        return Ok(None);
    }

    loop {
        let children: Vec<Pid> = running
            .iter()
            .filter(|process| !family.contains(&process.pid()))
            .filter(|process| {
                process
                    .parent()
                    .is_some_and(|parent| family.contains(&parent))
            })
            .map(|process| process.pid())
            .collect();
        if children.is_empty() {
            break;
        }
        family.extend(children);
    }

    let used = running
        .iter()
        .filter(|process| family.contains(&process.pid()))
        .map(|process| {
            let used = ProcessUse {
                cpu_time: Duration::from_millis(process.accumulated_cpu_time()),
                bytes_written: process.disk_usage().total_written_bytes,
            };

            (process.pid(), used)
        })
        .collect();

    Ok(Some(ResourceUse(used)))
}

fn what_to_read() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_cmd(UpdateKind::Always)
        .with_exe(UpdateKind::Always)
        .without_tasks()
}

fn processes(which: ProcessesToUpdate<'_>, wanted: ProcessRefreshKind) -> Result<System, MmcError> {
    let mut system = System::new().map_err(MmcError::Processes)?;
    system.refresh_processes_specifics(which, true, wanted);

    Ok(system)
}

fn ask_to_stop(process: &Process) {
    let is_signalled = process.kill_with(Signal::Term).is_some();
    // Windows has no `SIGTERM`; `taskkill` without `/F` asks the windows to close.
    if cfg!(windows) && !is_signalled {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &process.pid().to_string()])
            .status();
    }
}

fn is_java(process: &Process) -> bool {
    let started_as = process.cmd().first().map(Path::new);

    [process.exe(), started_as]
        .into_iter()
        .flatten()
        .filter_map(|path| path.file_stem())
        .any(|name| name == "java" || name == "javaw")
}

// The launcher gives each game `-Djava.library.path=<instance>/natives`.
fn natives_folders(command: &[OsString]) -> impl Iterator<Item = &Path> {
    command
        .iter()
        .filter_map(|argument| argument.to_str()?.strip_prefix(NATIVES_ARGUMENT))
        .map(Path::new)
        .filter(|natives| natives.file_name().is_some_and(|name| name == "natives"))
}

fn loads_natives_of(command: &[OsString], instance: &Path) -> bool {
    natives_folders(command).any(|natives| {
        natives
            .parent()
            .and_then(|folder| folder.canonicalize().ok())
            .is_some_and(|folder| folder == instance)
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::loads_natives_of;

    #[test]
    fn only_the_natives_of_that_very_instance_count() {
        let instances = tempfile::tempdir().expect("a temp dir");
        for name in ["pack", "pack 2"] {
            std::fs::create_dir(instances.path().join(name)).expect("an instance");
        }
        let root = instances.path().canonicalize().expect("canonical");
        let command = |natives: &str| {
            let argument = format!("-Djava.library.path={}/{natives}", root.display());
            vec![OsString::from("java"), argument.into()]
        };

        assert!(loads_natives_of(
            &command("pack/natives"),
            &root.join("pack")
        ));
        assert!(!loads_natives_of(
            &command("pack 2/natives"),
            &root.join("pack")
        ));
        assert!(!loads_natives_of(
            &command("pack/libraries"),
            &root.join("pack")
        ));
        assert!(!loads_natives_of(&command("pack"), &root.join("pack")));
    }
}
