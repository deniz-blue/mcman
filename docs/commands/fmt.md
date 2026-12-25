# `mcman fmt`

Tidies up how `mcman.kdl` is written. What it says stays the same: nothing is reordered and every comment is kept.

<<< @/examples/commands/fmt.sh{sh}

<!--@include: @/generated/commands/fmt.md-->

It sets:

- indentation to 4 spaces, or tabs if the file already uses them
- one space between words, none around `=`
- quotes only where they are needed, so `"sodium"` becomes `sodium` and `"1.21.1"` stays
- one node on each line
- at most one blank line in a row

`--check` changes nothing. It names the files that are not formatted and exits with 1, for CI.

A file that is not valid KDL is reported, and then no file is written.

In your editor, "Format Document" does the same through [`mcman lsp`](./lsp.md).
