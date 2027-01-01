use mcman_io::relative_path::RelativePath;
use mcman_kdl::{KdlDocument, KdlMaybeRead, KdlWrite, Reader};
use mcman_model::lockfile::{Entry, Locked};

pub fn entry_of_stored<D: KdlWrite + Clone>(locked: &Locked<D>, node_name: &str) -> Entry {
    let stored = Locked {
        directory: RelativePath::root(),
        ..locked.clone()
    };
    let mut document = KdlDocument::new();
    document.nodes_mut().push(stored.to_kdl(node_name));
    document.autoformat();

    Entry {
        kdl: Some(document.to_string()),
        ..Entry::default()
    }
}

pub fn stored_in<D: KdlMaybeRead>(entry: &Entry) -> Option<Locked<D>> {
    let document: KdlDocument = entry.kdl.as_deref()?.parse().ok()?;
    let mut errors = Default::default();
    let mut reader = Reader::new(document.nodes().first()?, &mut errors);

    Locked::read_with(&mut reader)
}
