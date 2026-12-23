use mcman_kdl::{
    AskEntries, DescribedEntry, Errors, KdlNode, KdlRead, NodeDescription, Reader, ValueKind,
};
use mcman_model::manifest::Manifest;

#[test]
fn every_read_of_every_node_is_described() {
    let root = Manifest::describe();
    let ask_root: AskEntries = |reader| {
        Manifest::read(reader);
    };
    check(&root, ask_root);

    let mut walked = 0;
    for node in root.reachable_nodes() {
        for child in &node.children {
            check(&child.describe(), child.ask);
            walked += 1;
        }
    }
    for child in &root.children {
        check(&child.describe(), child.ask);
    }

    assert!(walked > 0);
}

fn check(node: &NodeDescription, ask: AskEntries) {
    assert!(
        !node.reads_raw_children,
        "`{}` reads children the description cannot see",
        node.name
    );

    let variants: Vec<Option<&str>> = match node.variants.as_slice() {
        [] => vec![None],
        variants => variants.iter().map(|variant| Some(variant.name)).collect(),
    };

    for variant in variants {
        let described = node.entries_with(variant);
        assert!(
            !described.is_empty() || !node.children.is_empty(),
            "`{}` describes nothing",
            node.name
        );

        for written in written_forms(node.name, &described, variant) {
            let mut errors = Errors::default();
            let mut reader = Reader::new(&written, &mut errors);
            ask(&mut reader);

            for read in &reader.asked().entries {
                assert!(
                    described.iter().any(|known| {
                        known.entry.name == read.entry.name && known.position == read.position
                    }),
                    "reading `{written}` asks for `{}`, which the description does not have",
                    read.entry.name
                );
            }
        }
    }
}

fn written_forms(name: &str, entries: &[DescribedEntry], variant: Option<&str>) -> Vec<KdlNode> {
    let mut bare = KdlNode::new(name);
    for entry in entries.iter().filter(|entry| !entry.is_property()) {
        bare.push(samples(entry, variant).swap_remove(0));
    }

    let mut all = bare.clone();
    let mut forms = vec![KdlNode::new(name), bare.clone()];

    for entry in entries.iter().filter(|entry| entry.is_property()) {
        for value in samples(entry, variant) {
            let mut one = bare.clone();
            one.push((entry.entry.name, value.clone()));
            forms.push(one);
        }
        all.push((entry.entry.name, samples(entry, variant).swap_remove(0)));
    }

    for entry in entries.iter().filter(|entry| entry.is_property()) {
        for value in samples(entry, variant) {
            let mut every = all.clone();
            every.insert(entry.entry.name, value);
            forms.push(every);
        }
    }

    forms
}

fn samples(entry: &DescribedEntry, variant: Option<&str>) -> Vec<String> {
    let one = |value: &str| vec![value.to_owned()];

    match entry.entry.values {
        ValueKind::Variant => one(variant.unwrap_or("unknown")),
        ValueKind::OneOf(choices) => choices
            .iter()
            .map(|choice| choice.name.to_owned())
            .collect(),
        ValueKind::Url => one("https://example.com/a.jar"),
        ValueKind::Path(_) | ValueKind::Location => one("a.jar"),
        ValueKind::Text | ValueKind::Number | ValueKind::Boolean | ValueKind::Domain(_) => one("a"),
    }
}
