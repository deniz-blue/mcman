# Lockfile and store

## `mcman.lock`

The first build records what each entry turned into: versions, URLs and checksums. Later builds use that record, so the same `mcman.kdl` keeps giving the same files.

- `mcman build` looks up only what the lockfile doesn't have yet.
- `mcman update` looks everything up again, or only the entries you name.
- `mcman build --locked` fails where it would have to look something up. Use it in CI.

Your own files work differently. `use file` and `use folder` are read on every build, inside a [`package`](../reference/package.md) too, and `--locked` fails if one has changed.

## `.mcman.state.json`

The list of files mcman has written, which is how it knows what it may overwrite or delete. It describes one checkout, so don't commit it.

## The store

Downloads, builds and cached API responses are shared between projects, in `~/.cache/mcman` on Linux. To put them somewhere else, use `--store <path>` or [set it for your machine](../reference/config.md).

`mcman store clear` deletes it all.
