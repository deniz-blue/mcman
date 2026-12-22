pub fn with_line_endings_of(old: &str, new: String) -> String {
    let crlf = old.contains('\n') && old.matches('\n').count() == old.matches("\r\n").count();

    match crlf {
        true => new.replace("\r\n", "\n").replace('\n', "\r\n"),
        false => new,
    }
}
