use std::path::Path;

use miette::{bail, Result};

use crate::{core::AppContext, lockfile::LockedTarget, manifest::TargetType, output::TaskHandle};

mod files;
mod mrpack;
mod packwiz;

pub async fn materialize(
    ctx: &AppContext,
    root: &Path,
    target: &mut LockedTarget,
    task: &TaskHandle,
) -> Result<()> {
    match target.kind {
        TargetType::Files | TargetType::Client | TargetType::Server => {
            files::materialize(ctx, root, target, task).await
        }
        TargetType::Packwiz => packwiz::materialize(ctx, root, target, task).await,
        TargetType::Mrpack => mrpack::materialize(ctx, root, target, task).await,
        TargetType::Unsup => bail!("a `{}` target cannot be built yet", target.kind),
    }
}
