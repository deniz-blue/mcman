use crate::{Entry, EntryId, Folder, Row};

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
    let index = if let Some(index) = entries.iter().position(|entry| entry.id == id) {
        index
    } else {
        let row = Row::Folder(Folder::Directory, Vec::new());
        let mut folder = Entry::new(id, &file.folder[from..end], row);
        folder.folder = file.folder[..from.saturating_sub(1)].to_owned();
        entries.push(folder);
        entries.len() - 1
    };

    place(&mut entries[index].children, file, end + 1);
}

fn sort(entries: &mut [Entry]) {
    entries.sort_by_cached_key(|entry| {
        (
            !matches!(entry.row, Row::Folder(Folder::Directory, _)),
            entry.name.to_lowercase(),
        )
    });

    for entry in entries {
        sort(&mut entry.children);
    }
}
