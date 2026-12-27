use mcman_io::relative_path::RelativePath;
use miette::Result;
use tokio::io::AsyncRead;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RemoteEntry {
    pub is_file: bool,
    pub length: u64,
    pub modified: i64,
    pub executable: bool,
}

pub(crate) trait RemoteFolder {
    async fn entry(&self, path: &RelativePath) -> Result<Option<RemoteEntry>>;

    async fn read(&self, path: &RelativePath, chunk: &mut dyn FnMut(&[u8])) -> Result<()>;

    async fn write(
        &self,
        path: &RelativePath,
        contents: impl AsyncRead + Unpin,
        executable: bool,
    ) -> Result<()>;

    async fn discard_unfinished_write(&self, path: &RelativePath) -> Result<()>;

    async fn remove_file(&self, path: &RelativePath) -> Result<()>;

    async fn remove_folder_if_empty(&self, path: &RelativePath) -> bool;
}
