# `mcman.kdl`

The project file, written in [KDL](https://kdl.dev/).

| Line | What it declares |
| --- | --- |
| [`platform`](./platforms.md) | The Minecraft version, and a mod loader or server software |
| [`use`](./use.md) | Something to add |
| [`dir`](#dir) | The folder to put it in |
| [`package`](./package.md) | Files built from other things |
| [`include`](../commands/import.md#include) | A modpack to build on |
| [`target`](../concepts/targets.md) | Something to write |
| [`group`](../concepts/targets.md#groups) | Entries shared by only some targets |
| [`meta`](#meta) | A pack's name, version and so on |

## `dir`

`use` and `package` lines inside a `dir` are installed in that folder. Outside one, they go at the top of the target. Folders nest:

```kdl
dir config {
	use file "./paper.yml"

	dir luckperms {
		use file "./luckperms.conf"
	}
}
```

That gives `config/paper.yml` and `config/luckperms/luckperms.conf`.

`meta:side` and `meta:overwrite` on a `dir` apply to everything inside it, unless an entry sets its own:

```kdl
dir mods meta:side=client {
	use modrinth modmenu
}
```

## `meta`

```kdl
meta name="My Pack" version="1.0.0" author="me" description="Our server pack"
```

Used by [pack targets](../commands/export.md). A `meta` inside a group applies to that group's targets.

## `target`

```kdl
target pack path="./pack" type=packwiz side=client
```

The first word is the target's name: letters, digits, `-`, `_` and `.`, and no two the same. `side` is only for `packwiz`. See [Targets](../concepts/targets.md) for the types.
