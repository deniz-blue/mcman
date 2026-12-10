# Lockfile and store

## `mcman.lock`

The first build records what each entry turned into: versions, URLs and checksums. Later builds use that record, so the same `mcman.kdl` keeps giving the same files.

- `mcman build` looks up only what the lockfile doesn't have yet.
- `mcman update` looks everything up again, or only the entries you name.
- `mcman build --locked` fails where it would have to look something up. Use it in CI.

Your own files work differently. `use file` and `use folder` are read on every build, and `--locked` fails if one has changed. Files inside a [`package`](../reference/package.md) are only read again by `mcman update`.

## `.mcman.state.json`

The list of files mcman has written, which is how it knows what it may overwrite or delete. It describes one checkout, so don't commit it.

## The store

Downloads, builds and cached API responses are shared between projects, in `~/.cache/mcman` on Linux. To put them somewhere else, use `--store <path>`, the `MCMAN_STORE` environment variable, or `~/.config/mcman/config.toml`:

```toml
store = "/mnt/big-disk/mcman"
```

`mcman store clear` deletes it all.
