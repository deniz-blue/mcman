pub const LATEST: &str = "latest";

pub fn exact_version(written: Option<&str>) -> Option<&str> {
    written.filter(|version| *version != LATEST)
}
