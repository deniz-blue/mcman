use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use mcman_ops::play::{own_files::OwnFilesAnswer, PlayAnswers, PlayOutcome};

use crate::{
    app::{
        play::{Game, Question},
        App,
    },
    play_jobs::{changes, launch, look_for_the_game, stop, Sighting},
};

const BETWEEN_LOOKS: Duration = Duration::from_secs(1);
const BETWEEN_LOOKS_WHILE_STARTING: Duration = Duration::from_millis(300);
const NO_GAME_CAME: &str = "the game did not start, check Prism";

impl App {
    pub(crate) fn watch_the_game(&mut self, now: Instant) {
        let quiet_limit = self.launcher_search.quiet_limit;
        let Some(session) = self.session_mut() else {
            return;
        };
        let between = match session.game {
            Game::Starting => BETWEEN_LOOKS_WHILE_STARTING,
            _ => BETWEEN_LOOKS,
        };
        let looks_for_the_game = !matches!(session.game, Game::Stopping(_))
            && session.game_poll.starts_if_due(now, between);
        let lists_changes = !session.is_building
            && !session.is_pulling
            && session.changes_poll.starts_if_due(now, BETWEEN_LOOKS);
        let instance = session.played_in.instance.clone();
        let pending_launch = if looks_for_the_game && session.game == Game::Starting {
            session.pending_launch.take()
        } else {
            None
        };
        let cache = Arc::clone(&session.cache);

        if looks_for_the_game {
            let instance = instance.clone();
            self.ask_for_the_play_page(
                move |_, _| look_for_the_game(instance, pending_launch, quiet_limit),
                App::looked_for_the_game,
            );
        }
        if lists_changes {
            self.ask_for_the_play_page(
                move |ctx, played| async move { changes(&ctx, played, &instance, &cache).await },
                App::listed_the_changes,
            );
        }
    }

    pub(crate) fn launch(&mut self) {
        let Some(session) = self.session_mut() else {
            return;
        };
        if session.is_building || !matches!(session.game, Game::Stopped) {
            return;
        }
        session.is_building = true;
        session.question = None;
        session.problem = None;
        let listed = session.played_in.clone();
        let answers = session.answers;
        let cache = Arc::clone(&session.cache);
        self.ask_for_the_play_page(
            move |ctx, played| async move { launch(&ctx, played, &listed, answers, &cache).await },
            App::launch_ended,
        );
    }

    pub(super) fn answer_about_own_files(&mut self, answer: OwnFilesAnswer) {
        if let Some(session) = self.session_mut() {
            session.answers.own_files = Some(answer);
            session.cursor = None;
        }
        self.launch();
    }

    pub(super) fn play_over_the_changes(&mut self) {
        if let Some(session) = self.session_mut() {
            session.answers.build_over_changes = true;
            session.cursor = None;
        }
        self.launch();
    }

    fn launch_ended(&mut self, outcome: Result<PlayOutcome, String>) {
        let Some(session) = self.session_mut() else {
            return;
        };
        session.is_building = false;
        match outcome {
            Ok(PlayOutcome::AlreadyRunning(game)) => session.game = Game::Running(game),
            Ok(PlayOutcome::AskAboutOwnFiles(own)) => {
                session.question = Some(Question::OwnFiles(own));
                session.cursor = None;
            }
            Ok(PlayOutcome::AskAboutChanges(found)) => {
                session.changes = Some(Arc::new(found));
                session.question = Some(Question::PlayUndoesChanges);
                session.cursor = None;
            }
            Ok(PlayOutcome::Launched {
                backup,
                pending_launch,
            }) => {
                session.game = Game::Starting;
                session.pending_launch = Some(Box::new(pending_launch));
                session.answers = PlayAnswers::default();
                session.backup = backup.or(session.backup.take());
                session.game_poll.ask_again_at_once();
                self.read_the_lockfile_again();
            }
            Err(error) => session.problem = Some(error),
        }
    }

    fn looked_for_the_game(&mut self, seen: Result<Sighting, String>) {
        let Some(session) = self.session_mut() else {
            return;
        };
        session.game_poll.ended(Instant::now());
        if matches!(session.game, Game::Stopping(_)) {
            return;
        }
        match seen {
            Ok(Sighting::Game(game)) => {
                session.problem.take_if(|problem| problem == NO_GAME_CAME);
                session.game = Game::Running(game);
            }
            Ok(Sighting::Preparing(pending_launch)) => {
                if session.game == Game::Starting {
                    session.pending_launch = Some(pending_launch);
                }
            }
            Ok(Sighting::NoGame) if session.game == Game::Starting => {}
            Ok(Sighting::NoGame | Sighting::LauncherGone) => session.game = Game::Stopped,
            Ok(Sighting::NoGameComing) => {
                session.game = Game::Stopped;
                session.problem = Some(NO_GAME_CAME.to_owned());
            }
            Err(error) => {
                session.game = Game::Stopped;
                session.problem = Some(error);
            }
        }
    }

    pub(crate) fn kill_the_game(&mut self) {
        let Some(session) = self.session_mut() else {
            return;
        };
        let Game::Running(game) = session.game.clone() else {
            return;
        };
        session.game = Game::Stopping(game.clone());
        session.problem = None;
        self.ask_for_the_play_page(move |_, _| stop(game), App::stop_ended);
    }

    pub(super) fn restart_the_game(&mut self) {
        if let Some(session) = self.session_mut() {
            session.restarts = true;
            session.cursor = None;
        }
        self.kill_the_game();
    }

    fn stop_ended(&mut self, stopped: Result<(), String>) {
        let Some(session) = self.session_mut() else {
            return;
        };
        session.changes_poll.ask_again_at_once();
        let restarts = std::mem::take(&mut session.restarts);
        match stopped {
            Ok(()) => {
                session.game = Game::Stopped;
                if restarts {
                    self.launch();
                }
            }
            Err(error) => {
                session.game = Game::Unknown;
                session.game_poll.ask_again_at_once();
                session.problem = Some(error);
            }
        }
    }
}
