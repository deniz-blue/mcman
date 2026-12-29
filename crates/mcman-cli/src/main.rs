use clap::Parser;
use mcman_cli::cli::Cli;
use miette::{IntoDiagnostic, MietteHandlerOpts, Result};
use textwrap::WordSplitter;

#[tokio::main]
async fn main() -> Result<()> {
    miette::set_hook(Box::new(|_| {
        let whole_words = MietteHandlerOpts::new()
            .break_words(false)
            .word_splitter(WordSplitter::NoHyphenation);
        Box::new(whole_words.build())
    }))
    .into_diagnostic()?;

    Cli::parse().run().await
}
