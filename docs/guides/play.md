# Play your pack while editing

Run your pack in Prism Launcher from [`mcman edit`](../commands/edit.md), change things while you play, then pull the changes back into the pack.

## What you need

- [Prism Launcher](https://prismlauncher.org/), installed as a Flatpak or with `prismlauncher` on your `PATH`. MultiMC won't work for this.
- A `client` target in `mcman.kdl`:

```kdl
platform minecraft version="1.21.1"
platform fabric

use modrinth sodium

target client path="./client" type=client    // to play
```

If your Prism data is somewhere unusual, set `PRISMLAUNCHER_DATA_DIR` to that folder.

## Play

Open your pack with `mcman edit`, move to the client target and press `p`. Pick an instance, or make a new one named after your pack. Then **Launch**.

## Keep what you changed

Add a mod or change a config in game. It's listed under the buttons, and **Pull** puts what's ticked into your pack. [`mcman pull`](../commands/pull.md) says what gets ticked for you.

The [`edit` page](../commands/edit.md#playing-and-building) has the rest: killing and restarting, your own files in the instance, and the backup.
