# `mcman diff`

What changed in your pack between two versions of `mcman.lock`. Without names it compares your last commit with what you have now.

<<< @/examples/commands/diff.sh{sh}

<!--@include: @/generated/commands/diff.md-->

`FROM` and `TO` are a branch, a tag, a commit or a path to a lockfile. A version without a `mcman.lock` counts as empty.

It lists:

- what was added, removed and updated, with the versions
- Minecraft and loader versions
- your own files (`use file` and `use folder`) that changed
- mods that moved to another folder or side

A mod in several targets is listed once. Targets are named only when a change misses some of them.

`--markdown` prints the same as headings and lists, with links to project pages, ready to paste in Discord or a release.
