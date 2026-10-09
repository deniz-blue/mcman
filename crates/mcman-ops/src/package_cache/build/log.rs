use std::{
    io,
    path::{Path, PathBuf},
};

use tokio::{fs::File, io::AsyncWriteExt};

const HELD_BYTES: usize = 64 * 1024;

pub struct BuildLog {
    path: PathBuf,
    held: String,
    file: Option<File>,
}

impl BuildLog {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            held: String::new(),
            file: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn spilled(&self) -> bool {
        self.file.is_some()
    }

    pub async fn line(&mut self, text: &str) -> io::Result<()> {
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
