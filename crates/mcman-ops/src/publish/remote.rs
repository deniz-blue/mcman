use async_trait::async_trait;
use mcman_io::relative_path::RelativePath;
use miette::Result;
use tokio::io::AsyncRead;

pub(crate) const UNFINISHED: &str = ".mcman-upload";
pub(crate) const READ_AT_ONCE: usize = 256 * 1024;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RemoteEntry {
    pub is_file: bool,
    pub length: u64,
    pub modified: i64,
    pub executable: bool,
}

#[async_trait]
pub(crate) trait RemoteFolder: Send + Sync {
    fn transfers_at_once(&self) -> usize;

    fn is_encrypted(&self) -> bool;

    async fn entry(&self, path: &RelativePath) -> Result<Option<RemoteEntry>>;

    async fn read(
        &self,
        path: &RelativePath,
        chunk: &mut (dyn for<'a> FnMut(&'a [u8]) + Send),
    ) -> Result<()>;

    async fn write(
        &self,
        path: &RelativePath,
        contents: &mut (dyn AsyncRead + Unpin + Send),
        executable: bool,
    ) -> Result<()>;

    async fn discard_unfinished_write(&self, path: &RelativePath) -> Result<()>;

    async fn remove_file(&self, path: &RelativePath) -> Result<()>;

    async fn remove_folder_if_empty(&self, path: &RelativePath) -> bool;

    async fn close(self: Box<Self>);
}

pub(crate) fn path_in(folder: &str, path: &RelativePath) -> String {
    match folder {
        "" => path.to_string(),
        _ => format!("{}/{path}", folder.trim_end_matches('/')),
    }
}

pub(crate) fn folders_above(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/')
        .filter(|(end, _)| *end > 0)
        .map(|(end, _)| &path[..end])
}
