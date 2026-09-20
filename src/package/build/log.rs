use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
};

use tokio::{fs::File, io::AsyncWriteExt};

const HELD_BYTES: usize = 64 * 1024;
const TAIL_LINES: usize = 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pipe {
    Stdout,
    Stderr,
}

pub struct BuildLog {
    path: PathBuf,
    held: String,
    stdout: VecDeque<String>,
    stderr: VecDeque<String>,
    file: Option<File>,
}

impl BuildLog {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            held: String::new(),
            stdout: VecDeque::new(),
            stderr: VecDeque::new(),
            file: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn spilled(&self) -> bool {
        self.file.is_some()
    }

    pub fn tail(&self, pipe: Pipe) -> String {
        let kept = match pipe {
            Pipe::Stdout => &self.stdout,
            Pipe::Stderr => &self.stderr,
        };

        kept.iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub async fn line(&mut self, pipe: Pipe, text: &str) -> io::Result<()> {
        let kept = match pipe {
            Pipe::Stdout => &mut self.stdout,
            Pipe::Stderr => &mut self.stderr,
        };

        kept.push_back(text.to_owned());
        while kept.len() > TAIL_LINES {
            kept.pop_front();
        }

        if let Some(file) = &mut self.file {
            return file.write_all(format!("{text}\n").as_bytes()).await;
        }

        self.held.push_str(text);
        self.held.push('\n');

        if self.held.len() > HELD_BYTES {
            self.spill().await?;
        }

        Ok(())
    }

    pub async fn flush(&mut self) -> io::Result<()> {
        match &mut self.file {
            Some(file) => file.flush().await,
            None => Ok(()),
        }
    }

    async fn spill(&mut self) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let mut file = File::create(&self.path).await?;
        file.write_all(self.held.as_bytes()).await?;

        self.held = String::new();
        self.file = Some(file);

        Ok(())
    }
}
