# `mcman build`

```sh
mcman build               # every target
mcman build server pack   # only these two
mcman build --locked      # don't look anything up
```

Looks up whatever [`mcman.lock`](../concepts/lockfile.md) doesn't have yet, downloads and builds it, and writes the [targets](../concepts/targets.md).

## `mcman update` {#update}

```sh
mcman update                    # everything
mcman update lithium luckperms  # only these entries
```

Looks entries up again and rewrites `mcman.lock`. It doesn't touch any target, so run `mcman build` afterwards.

## `mcman explain` {#explain}

Prints what goes into each target, without downloading anything:

```sh
$ mcman explain server
target server
  platform minecraft version="1.21.1"
  platform fabric
  dir mods
    use modrinth lithium
```
