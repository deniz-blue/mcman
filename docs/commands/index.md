# Commands

| Command | What it does |
| --- | --- |
| [`mcman init project`](./init.md) | Write a new `mcman.kdl` |
| [`mcman init mmc`](./init.md#mmc) | Write a MultiMC or Prism Launcher instance |
| [`mcman build`](./build.md) | Build targets |
| [`mcman update`](./build.md#update) | Move to newer versions |
| [`mcman explain`](./build.md#explain) | Show what goes into each target |
| [`mcman edit`](./edit.md) | Change a pack in the terminal |
| [`mcman lsp`](./lsp.md) | Check and complete `mcman.kdl` in an editor |
| [`mcman api`](./api.md) | Query Modrinth, Mojang and others |
| [`mcman store clear`](../concepts/lockfile.md#the-store) | Delete cached downloads |
| [`mcman completions`](../installation.md#shell-completions) | Print a shell completion script |

`build`, `update` and `explain` use the nearest `mcman.kdl`, looking in the current folder and then upwards. `-f <file>` picks one.

Packs are handled in `mcman.kdl` itself: see [Import](./import.md) and [Export](./export.md).
