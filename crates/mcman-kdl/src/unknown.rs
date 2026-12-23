pub(crate) fn closest<'a>(
    found: &str,
    known: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    known
        .into_iter()
        .map(|name| (strsim::damerau_levenshtein(found, name), name))
        .filter(|(distance, name)| distance * 3 <= name.chars().count())
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, name)| name)
}

pub(crate) fn unknown_name(what: &str, found: &str, known: &[&str]) -> String {
    match closest(found, known.iter().copied()) {
        Some(name) => format!("{what} `{found}`, did you mean `{name}`?"),
        None => format!("{what} `{found}`, expected one of: {}", known.join(", ")),
    }
}
