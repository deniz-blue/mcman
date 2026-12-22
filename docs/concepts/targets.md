# Targets

A target is one thing `mcman build` writes, either a folder or a modpack.

```kdl
target server path="./server" type=server
```

`path` is relative to `mcman.kdl`. Without one, the target writes next to it.

| `type` | What it writes |
| --- | --- |
| `files` (default) | A folder with everything |
| `server` | A folder without client-only entries |
| `client` | A folder without server-only entries |
| `packwiz` | A [packwiz pack](../commands/export.md#packwiz) |
| `mrpack` | A [Modrinth modpack](../commands/export.md#mrpack) |
| `packweave` | A [packweave pack](../commands/export.md#packweave) |
| `unsup` | An [unsup manifest](../commands/export.md#unsup) |

## Sides

`meta:side=client` or `meta:side=server` limits an entry to one side. It works on `use`, `package` and `dir`; without it an entry is for both.

```kdl
dir mods {
	use modrinth lithium
	use modrinth modmenu meta:side=client
}
```

## Groups

A `group` gives different targets different things. A target gets what is declared in its own group and in every group around it.

```kdl
platform minecraft version="1.21.1"

dir config {
	use file "./server.properties"
}

group fabric {
	platform fabric

	dir mods {
		use modrinth lithium
	}

	target fabric-server path="./fabric" type=server
}

group paper {
	platform paper

	dir plugins {
		use modrinth luckperms
	}

	target paper-server path="./paper" type=server
}
```

Both servers get `server.properties`. Only `fabric-server` gets Lithium.

## Two files at one path

- Your own `use` and `package` entries replace a file at the same path from an [`include`](../commands/import.md#include). A client-only or server-only entry replaces it for that side only.
- Two of your entries that put different files at one path are an error. So are two includes that do, until a `use` says which file you want.
- The same file listed twice is installed once.

`packwiz` and `packweave` packs can't hold a different config file for each side. `mrpack` and `unsup` can.

## What a build does to a folder

- A file you changed by hand is left alone, and the build prints `Kept`. So is a file that was there before mcman. `meta:overwrite=#true` on an entry makes mcman overwrite it.
- Removing an entry deletes the files it added, unless you changed them.
- `mcman build` with no target names also removes the files of targets you deleted from `mcman.kdl`.
- mcman never writes inside `.git`, or over `mcman.kdl`, `mcman.lock` or `.mcman.state.json`.
