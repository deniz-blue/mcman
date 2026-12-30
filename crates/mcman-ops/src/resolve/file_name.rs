const LOADER_WORDS: [&str; 10] = [
    "fabric", "quilt", "forge", "neoforge", "paper", "spigot", "bukkit", "velocity", "bungee", "mc",
];
const SEPARATORS: [char; 4] = ['-', '_', '+', ' '];
const EXTENSIONS: [&str; 2] = [".jar", ".zip"];

pub(crate) struct FileName<'a> {
    pub project: &'a str,
    pub version: Option<&'a str>,
}

impl<'a> FileName<'a> {
    pub fn read(file_name: &'a str) -> Self {
        let stem = without_extension(file_name);
        let version_at = words(stem)
            .skip(1)
            .find(|(_, word)| is_version(word))
            .map(|(at, _)| at);
        let (project, version) = match version_at {
            Some(at) => (&stem[..at], Some(&stem[at..])),
            None => (stem, None),
        };

        Self {
            project: without_trailing_loaders(project.trim_end_matches(SEPARATORS)),
            version: version.map(without_trailing_loaders),
        }
    }
}

pub(crate) fn differing_parts(before: &str, after: &str) -> Option<(String, String)> {
    let (before, after) = (without_extension(before), without_extension(after));
    let old: Vec<(usize, &str)> = words(before).collect();
    let new: Vec<(usize, &str)> = words(after).collect();
    let shortest = old.len().min(new.len());
    let same_word = |(old, new): &(&(usize, &str), &(usize, &str))| old.1 == new.1;

    let mut leading = old.iter().zip(&new).take_while(same_word).count();
    let mut trailing = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(shortest - leading)
        .take_while(same_word)
        .count();

    if before == after {
        return None;
    }
    while leading + trailing >= shortest && leading + trailing > 0 {
        if trailing > 0 {
            trailing -= 1;
        } else {
            leading -= 1;
        }
    }

    let middle = |stem: &str, words: &[(usize, &str)]| {
        let from = words.get(leading).map_or(stem.len(), |word| word.0);
        let to = match trailing {
            0 => stem.len(),
            _ => words[words.len() - trailing].0,
        };

        stem[from..to].trim_matches(SEPARATORS).to_owned()
    };

    Some((middle(before, &old), middle(after, &new)))
}

fn without_extension(file_name: &str) -> &str {
    EXTENSIONS
        .iter()
        .find_map(|extension| file_name.strip_suffix(extension))
        .unwrap_or(file_name)
}

fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive(SEPARATORS)
        .scan(0, |offset, piece| {
            let at = *offset;
            *offset += piece.len();

            Some((at, piece.trim_end_matches(SEPARATORS)))
        })
        .filter(|(_, word)| !word.is_empty())
}

fn is_version(word: &str) -> bool {
    let number = word
        .strip_prefix("mc")
        .or_else(|| word.strip_prefix(['v', 'V']))
        .unwrap_or(word);

    number.starts_with(|first: char| first.is_ascii_digit())
}

fn without_trailing_loaders(mut text: &str) -> &str {
    while let Some((rest, last)) = text.rsplit_once(SEPARATORS) {
        if !LOADER_WORDS
            .iter()
            .any(|loader| last.eq_ignore_ascii_case(loader))
        {
            break;
        }
        text = rest;
    }

    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(file_name: &str) -> (&str, Option<&str>) {
        let read = FileName::read(file_name);

        (read.project, read.version)
    }

    fn differing(before: &str, after: &str) -> Option<(String, String)> {
        differing_parts(before, after)
    }

    fn pair(before: &str, after: &str) -> (String, String) {
        (before.to_owned(), after.to_owned())
    }

    #[test]
    fn project_and_version_are_split_apart() {
        assert_eq!(
            split("lithium-neoforge-0.15.4+mc1.21.1.jar"),
            ("lithium", Some("0.15.4+mc1.21.1"))
        );
        assert_eq!(
            split("fabric-api-0.116.19+1.21.1.jar"),
            ("fabric-api", Some("0.116.19+1.21.1"))
        );
        assert_eq!(split("Vault.jar"), ("Vault", None));
        assert_eq!(split("modmenu-11.0.5.jar"), ("modmenu", Some("11.0.5")));
        assert_eq!(split("3dskinlayers-1.7.jar"), ("3dskinlayers", Some("1.7")));
        assert_eq!(
            split("ferritecore-7.0.3-neoforge.jar"),
            ("ferritecore", Some("7.0.3"))
        );
    }

    #[test]
    fn only_what_differs_between_two_names_is_kept() {
        assert_eq!(
            differing("create-1.21.1-6.0.9.jar", "create-1.21.1-6.0.10.jar"),
            Some(pair("6.0.9", "6.0.10"))
        );
        assert_eq!(
            differing(
                "architectury-13.0.9-neoforge.jar",
                "architectury-13.0.11-neoforge.jar"
            ),
            Some(pair("13.0.9", "13.0.11"))
        );
        assert_eq!(
            differing("a-1.0.jar", "a-1.0-hotfix.jar"),
            Some(pair("1.0", "1.0-hotfix"))
        );
        assert_eq!(differing("Vault.jar", "Vault.jar"), None);
        assert_eq!(differing("one.jar", "two.jar"), Some(pair("one", "two")));
    }
}
