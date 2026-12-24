use std::time::{Duration, Instant};

use crate::{process::ResourceUse, GameProcess, Instance, Launcher, MmcError};

pub const LAUNCHER_QUIET_LIMIT: Duration = Duration::from_secs(20);
const GONE_GAME_GRACE: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub struct PendingLaunch {
    launcher: Launcher,
    instance: Instance,
    last_launch_before: Option<String>,
    start_first_seen: Option<Instant>,
    quiet_from: Option<(Instant, ResourceUse)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchProgress {
    Preparing,
    GameRunning(GameProcess),
    LauncherClosed,
    NoGameComing,
}

impl PendingLaunch {
    pub(crate) fn of(launcher: &Launcher, instance: &Instance) -> Result<Self, MmcError> {
        Ok(Self {
            launcher: launcher.clone(),
            instance: instance.clone(),
            last_launch_before: instance.last_launch()?,
            start_first_seen: None,
            quiet_from: None,
        })
    }

    pub fn progress(&mut self, quiet_limit: Duration) -> Result<LaunchProgress, MmcError> {
        let now = Instant::now();
        let has_started = self.instance.last_launch()? != self.last_launch_before;

        if let Some(game) = self.instance.running_game()? {
            return Ok(LaunchProgress::GameRunning(game));
        }
        if has_started {
            let since = *self.start_first_seen.get_or_insert(now);
            if now.duration_since(since) >= GONE_GAME_GRACE.min(quiet_limit) {
                return Ok(LaunchProgress::NoGameComing);
            }
        }
        let Some(used) = self.launcher.resource_use()? else {
            return Ok(LaunchProgress::LauncherClosed);
        };
        match &self.quiet_from {
            Some((since, before)) if !used.shows_work_since(before, quiet_limit) => {
                if now.duration_since(*since) >= quiet_limit {
                    return Ok(LaunchProgress::NoGameComing);
                }
            }
            _ => self.quiet_from = Some((now, used)),
        }

        Ok(LaunchProgress::Preparing)
    }
}
