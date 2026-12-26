use mcman_kdl::KdlNamedNode;
use mcman_model::{addons::Addon, manifest::Directory};

use crate::{Entry, EntryId, EntryKind};

pub(crate) fn in_directories(files: Vec<Entry>) -> Vec<Entry> {
    let mut roots = Vec::new();

    for file in files {
        place(&mut roots, file, 0);
    }
    sort(&mut roots);

    roots
}

fn place(entries: &mut Vec<Entry>, file: Entry, from: usize) {
    if file.folder.len() <= from {
        entries.push(file);
        return;
    }
    let end = file.folder[from..]
        .find('/')
        .map_or(file.folder.len(), |slash| from + slash);
    let id = EntryId(format!("{}/", &file.folder[..end]));
    let index = match entries.iter().position(|entry| entry.id == id) {
        Some(index) => index,
        None => {
            let mut folder = Entry::new(id, EntryKind::Directory, &file.folder[from..end]);
            folder.folder = file.folder[..from.saturating_sub(1)].to_owned();
            folder.node = Directory::NODE_NAME;
            folder.takes = vec![Addon::NODE_NAME];
            entries.push(folder);
            entries.len() - 1
        }
    };

    place(&mut entries[index].children, file, end + 1);
}

fn sort(entries: &mut [Entry]) {
    entries.sort_by_cached_key(|entry| {
        (
            entry.kind != EntryKind::Directory,
            entry.name.to_lowercase(),
        )
    });

    for entry in entries {
        sort(&mut entry.children);
    }
}
