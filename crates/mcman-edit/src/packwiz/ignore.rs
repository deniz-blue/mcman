use ignore::gitignore::{Gitignore, GitignoreBuilder};

// packwiz ignores these before it reads `.packwizignore`, which may negate them.
const DEFAULTS: &[&str] = &[
    ".git/**",
    ".gitattributes",
    ".gitignore",
    ".DS_Store",
    "/*.zip",
    "*.mrpack",
    "packwiz.exe",
    "packwiz",
];

#[derive(Clone)]
pub struct PackwizIgnore(Gitignore);

impl PackwizIgnore {
    pub fn new(packwizignore: &str) -> Self {
        let mut builder = GitignoreBuilder::new("");

        for line in DEFAULTS.iter().copied().chain(packwizignore.lines()) {
            // A line that is not a pattern is skipped, as packwiz does.
            let _ = builder.add_line(None, line);
        }

        Self(builder.build().unwrap_or_else(|_| Gitignore::empty()))
    }

    pub fn excludes(&self, path: &str) -> bool {
        self.0.matched_path_or_any_parents(path, false).is_ignore()
    }

    pub fn excludes_folder(&self, path: &str) -> bool {
        self.0.matched_path_or_any_parents(path, true).is_ignore()
    }
}
