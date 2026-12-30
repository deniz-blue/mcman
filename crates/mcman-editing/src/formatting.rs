use std::path::PathBuf;

use mcman_edit::FileRewrite;
use mcman_io::fs::read_text;
use miette::{Result, WrapErr};

pub async fn plan_formatting(files: Vec<PathBuf>) -> Result<Vec<FileRewrite>> {
    let mut changes = Vec::new();

    for path in files {
        let before = read_text(&path).await?;
        let after = mcman_kdl::format(&before)
            .wrap_err_with(|| format!("could not format `{}`", path.display()))?;
        if after != before {
            changes.push(FileRewrite {
                path,
                before: Some(before.into()),
                after: Some(after.into()),
            });
        }
    }

    Ok(changes)
}
