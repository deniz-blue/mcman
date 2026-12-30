use miette::{Diagnostic, Report};

pub fn error_code(report: &Report) -> String {
    deepest(report, |diagnostic| {
        diagnostic.code().map(|code| code.to_string())
    })
}

pub fn help_of(report: &Report) -> String {
    deepest(report, |diagnostic| {
        diagnostic.help().map(|help| help.to_string())
    })
}

fn deepest(report: &Report, of: impl Fn(&dyn Diagnostic) -> Option<String>) -> String {
    let mut diagnostic: Option<&dyn Diagnostic> = Some(report.as_ref());
    let mut found = String::new();

    while let Some(current) = diagnostic {
        found = of(current).unwrap_or(found);
        diagnostic = current.diagnostic_source();
    }

    found
}
