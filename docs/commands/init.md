# `mcman init`

## `mcman init project [PATH]` {#project}

Writes a starter `mcman.kdl` and adds `.mcman.state.json` to `.gitignore`.

```sh
mcman init project                 # ./mcman.kdl
mcman init project my-server       # my-server/mcman.kdl
mcman init project servers/smp.kdl # that file
```

A path ending in `.kdl` is the file to write. Anything else is a folder, created if needed.

With `--from`, the project starts out with the contents of an existing pack: see [Import](./import.md#init-from).

## `mcman init mmc <FOLDER>` {#mmc}

Writes an instance folder for MultiMC or Prism Launcher:

```sh
mcman init mmc my-instance --minecraft 1.21.1 --fabric 0.16.10
```

- `--minecraft` is required. Add at most one loader: `--neoforge`, `--forge`, `--fabric` or `--quilt`, each with its version.
- `--name` sets the name shown in the launcher. The default is the folder's name.
- `--unsup <pack.toml URL> --unsup-version <version>` adds [unsup](https://git.sleeping.town/unascribed/unsup), which keeps the instance in sync with a packwiz pack.
