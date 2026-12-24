use std::{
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameProcess {
    pub pid: u32,
    pub started: SystemTime,
    start_time: u64,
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
        let system = processes(ProcessesToUpdate::All)?;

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
        let system = processes(ProcessesToUpdate::Some(&[self.id()]))?;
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

pub(crate) fn any_process(is_wanted: impl Fn(&Process) -> bool) -> Result<bool, MmcError> {
    let system = processes(ProcessesToUpdate::All)?;

    Ok(system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .filter(|process| process.status() != ProcessStatus::Zombie)
        .any(is_wanted))
}

fn processes(which: ProcessesToUpdate<'_>) -> Result<System, MmcError> {
    let mut system = System::new().map_err(MmcError::Processes)?;
    let wanted = ProcessRefreshKind::nothing()
        .with_cmd(UpdateKind::Always)
        .with_exe(UpdateKind::Always)
        .without_tasks();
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
fn loads_natives_of(command: &[OsString], instance: &Path) -> bool {
    command
        .iter()
        .filter_map(|argument| argument.to_str()?.strip_prefix("-Djava.library.path="))
        .map(Path::new)
        .any(|natives| {
            natives.file_name().is_some_and(|name| name == "natives")
                && natives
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
