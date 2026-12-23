# kdl-language-server

A language server for any KDL format that describes its nodes with `mcman-kdl`. From the description alone it gives syntax errors, completion, hover, symbols, folding and file links. A `Dialect` adds what only its own format knows.

It is laid out like `kdl-lsp`, from the KDL project's [kdl-rs](https://github.com/kdl-org/kdl-rs) (Apache-2.0): keep the open documents, parse on every change, publish diagnostics. No code is copied from it.
