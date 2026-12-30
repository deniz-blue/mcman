use crate::{link::Link, source_kind::SourceKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectAddress {
    pub source: SourceKind,
    pub project: String,
    pub version: Option<String>,
}

impl ProjectAddress {
    pub fn read(text: &str) -> Option<Self> {
        match Link::read(text) {
            Some(link) => Self::of_link(link),
            None => Self::of_site_and_project(text.trim()),
        }
    }

    fn of_link(link: Link) -> Option<Self> {
        let (source, project, version) = match link {
            Link::Modrinth { project, version } => (SourceKind::Modrinth, project, version),
            Link::CurseForge { slug, file } => (SourceKind::CurseForge, slug, file),
            Link::Hangar { project, version } => (SourceKind::Hangar, project, version),
            Link::Spigot { resource, version } => (SourceKind::Spigot, resource, version),
            Link::GitHub {
                repository, tag, ..
            } => (SourceKind::GitHub, repository.to_string(), tag),
            _ => return None,
        };

        Some(Self {
            source,
            project,
            version,
        })
    }

    fn of_site_and_project(text: &str) -> Option<Self> {
        let (site, project) = text.split_once('/')?;
        let source = SourceKind::with_project_pages()
            .find(|source| source.name().eq_ignore_ascii_case(site))?;
        let parts = match source {
            SourceKind::GitHub => 2,
            _ => 1,
        };
        let is_whole = project.split('/').count() == parts
            && project.split('/').all(|part| !part.is_empty())
            && !project.contains(char::is_whitespace);

        is_whole.then(|| Self {
            source,
            project: project.to_owned(),
            version: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<(SourceKind, String)> {
        ProjectAddress::read(text).map(|address| (address.source, address.project))
    }

    #[test]
    fn a_site_and_a_project_or_a_page_address_name_a_project() {
        let create = Some((SourceKind::Modrinth, "create".to_owned()));
        assert_eq!(read("modrinth/create"), create);
        assert_eq!(read("modrinth.com/mod/create"), create);
        assert_eq!(read("https://modrinth.com/mod/create"), create);
        assert_eq!(
            read("github/a/b"),
            Some((SourceKind::GitHub, "a/b".to_owned()))
        );
        assert_eq!(
            read("curseforge/jei"),
            Some((SourceKind::CurseForge, "jei".to_owned()))
        );
    }

    #[test]
    fn words_to_search_for_are_not_an_address() {
        for text in [
            "create",
            "a/b",
            "modrinth/",
            "github/a",
            "https://example.com/a.jar",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
