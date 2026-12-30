use std::{io::ErrorKind, path::Path};

use ini::{Ini, ParseOption};

use crate::MmcError;

const SECTION: &str = "General";

pub(crate) struct InstanceConfig(Ini);

impl InstanceConfig {
    pub fn read(path: &Path) -> Result<Option<Self>, MmcError> {
        let options = ParseOption {
            enabled_quote: true,
            enabled_escape: true,
            ..ParseOption::default()
        };

        match Ini::load_from_file_opt(path, options) {
            Ok(ini) => Ok(Some(Self(ini))),
            Err(ini::Error::Io(error)) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(source) => Err(MmcError::Config {
                path: path.to_owned(),
                source,
            }),
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        let value = self
            .0
            .get_from(Some(SECTION), key)
            .or_else(|| self.0.get_from(None::<String>, key))?;

        // Qt writes a leading `@` twice, since one starts a typed value.
        Some(match value.strip_prefix("@@") {
            Some(_) => &value[1..],
            None => value,
        })
    }
}

// The INI dialect of Qt's `QSettings`, which the launcher reads once `ConfigVersion` is there.
pub(crate) fn settings_text(entries: &[(&str, &str)]) -> String {
    let mut text = format!("[{SECTION}]\n");
    for (key, value) in entries {
        text.push_str(&format!("{key}={}\n", escaped(value)));
    }

    text
}

fn escaped(value: &str) -> String {
    let mut written = String::new();
    if value.starts_with('@') {
        written.push('@');
    }
    for character in value.chars() {
        match character {
            '\\' => written.push_str("\\\\"),
            '"' => written.push_str("\\\""),
            '\n' => written.push_str("\\n"),
            '\r' => written.push_str("\\r"),
            '\t' => written.push_str("\\t"),
            other => written.push(other),
        }
    }

    let needs_quotes =
        value.contains([';', ',', '=']) || value.starts_with(' ') || value.ends_with(' ');
    if needs_quotes {
        format!("\"{written}\"")
    } else {
        written
    }
}

#[cfg(test)]
mod tests {
    use super::{settings_text, InstanceConfig};

    // Written by Qt 6 with `QSettings`.
    const WRITTEN_BY_QT: &str = r#"[General]
InstanceDir=/home/someone/My Games/inst
at=@@at
back=C:\\x\\n
hash=pack #2
lead="  spaced  "
percent=100%
plain=neko client
quote=My \"pack\"
semi="a;b=c,d"
tab=a\tb
unicode=ąčę ✓ モッド
"#;

    const VALUES: [(&str, &str); 11] = [
        ("InstanceDir", "/home/someone/My Games/inst"),
        ("at", "@at"),
        ("back", "C:\\x\\n"),
        ("hash", "pack #2"),
        ("lead", "  spaced  "),
        ("percent", "100%"),
        ("plain", "neko client"),
        ("quote", "My \"pack\""),
        ("semi", "a;b=c,d"),
        ("tab", "a\tb"),
        ("unicode", "ąčę ✓ モッド"),
    ];

    #[test]
    fn values_are_written_as_qt_writes_them() {
        assert_eq!(settings_text(&VALUES), WRITTEN_BY_QT);
    }

    #[test]
    fn values_written_by_qt_are_read_back() {
        let folder = tempfile::tempdir().expect("a temp dir");
        let path = folder.path().join("written.cfg");
        std::fs::write(&path, WRITTEN_BY_QT).expect("writes");

        let settings = InstanceConfig::read(&path)
            .expect("reads")
            .expect("is there");

        for (key, value) in VALUES {
            assert_eq!(settings.get(key), Some(value), "{key}");
        }
    }

    #[test]
    fn a_file_with_no_section_is_read_too() {
        let folder = tempfile::tempdir().expect("a temp dir");
        let path = folder.path().join("instance.cfg");
        std::fs::write(&path, "InstanceType=OneSix\nname=Old one\n").expect("writes");

        let settings = InstanceConfig::read(&path)
            .expect("reads")
            .expect("is there");

        assert_eq!(settings.get("name"), Some("Old one"));
    }
}
