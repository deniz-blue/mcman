use std::io;

use mcman_docs::{docs_directory, write_generated_files};

fn main() -> io::Result<()> {
    for file in write_generated_files(&docs_directory())? {
        println!("wrote docs/{}", file.display());
    }

    Ok(())
}
