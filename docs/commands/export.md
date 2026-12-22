# Export

A pack is a [target](../concepts/targets.md) in `mcman.kdl`, and `mcman build` writes it:

```kdl
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"

meta name="My Pack" version="1.0.0"

dir mods {
	use modrinth sodium
	use modrinth modmenu meta:side=client
}

use folder "./files"

target "mrpack" path="./out/mrpack" type="mrpack"
target "packwiz" path="./out/packwiz" type="packwiz"
target "packweave" path="./out/packweave" type="packweave"
```

`mcman build` writes all three. `mcman build packwiz` writes only that one.

A pack can have the `minecraft`, `fabric`, `quilt`, `neoforge` and `forge` [platforms](../reference/platforms.md). Server platforms such as `paper` are an error. A `packwiz` or `mrpack` target without `platform minecraft` still builds, but warns that the pack names no Minecraft version.

## `mrpack` target {#mrpack}

A [Modrinth modpack](https://docs.modrinth.com/docs/modpacks/format_definition/):

```kdl
target "mrpack" path="./out/mrpack" type="mrpack"
```

- Writes one file, named after the target: `out/mrpack/mrpack.mrpack`.
- Downloads are listed in `modrinth.index.json`, with their side.
- Local and built files go in `overrides/`, `client-overrides/` or `server-overrides/`.
- Needs `meta version`. The pack name is `meta name`, or the target name, and `meta description` becomes the summary.

## `packwiz` target {#packwiz}

A [packwiz](https://packwiz.infra.link/) pack:

```kdl
target "packwiz" path="./out/packwiz" type="packwiz"
```

- Writes `pack.toml`, `index.toml` and a `.pw.toml` for each download. Host the folder and point your updater at `pack.toml`.
- Modrinth files get `<slug>.pw.toml`, with the project's title and an `[update.modrinth]` table, so `packwiz update` works on them. Other downloads are named after the file.
- Local and built files are copied in and indexed. `use file "./x.jar" url="…"` becomes a `.pw.toml` pointing at the URL.
- `side="client"` or `side="server"` on the target writes a pack with only that side's files.
- Only a `.pw.toml` can carry a side. A client-only or server-only local file is an error unless the target has `side=`.
- The same file listed once for the client and once for the server is packed once, for both.
- `meta:overwrite=#false` on a local file sets `preserve` in the index.
- `name`, `author`, `version` and `description` come from `meta`. Without a name, the target name is used.

## `packweave` target {#packweave}

A [packweave](https://github.com/packweavers/packweave) pack:

```kdl
target "packweave" path="./out/packweave" type="packweave"
```

- Writes `modpack.json`, `content/`, `overrides/` and `index.json`. Host the folder and point `packweaver.jar` at it. mcman does not add the jar itself.
- Downloads into `mods/`, `resourcepacks/`, `shaderpacks/` and `datapacks/` become `content/` files. Everything else goes in `overrides/`.
- Needs `platform minecraft`, and takes at most one loader.
- The pack version is `meta version`, or `1.0.0`.
- Client-only and server-only files in `overrides/` need a packweave updater newer than 2.0.1. Older ones install them on both sides.
- The same file listed once for the client and once for the server is packed once, for both.
- No `.packweaveunlock` is written, so the updater overwrites every file, `options.txt` included. `meta:overwrite=#false` on a file in `overrides/` is an error.

## `unsup` target {#unsup}

[unsup](https://git.sleeping.town/unascribed/unsup)'s own manifest format, without packwiz:

```kdl
target "unsup" path="./out/unsup" type="unsup"
```

Host the folder and give players an `unsup.ini` like this:

```ini
version=1
preset=minecraft
source_format=unsup
source=https://example.com/pack/manifest.json
```

- Writes `manifest.json`, `bootstrap.json`, `versions/` and `blobs/`. mcman does not add `unsup.jar` or `unsup.ini`.
- Downloads are listed by URL. Local and built files are copied into `blobs/`.
- Each file says which side it is for, which unsup reads when `use_envs` is on. `preset=minecraft` turns it on.
- A build that changes a file raises the version code by one and writes `versions/<code>.json`, which is how players who already have the pack update. The version name is `meta version`, or the code.
- The output folder is the pack's history. Keep it, and `.mcman.state.json`, from one build to the next. A build into an empty folder starts again at version 1, and players on a later version are never updated.
- `meta:overwrite=#false` is an error, as unsup has no way to say it.

To go the other way, see [Import](./import.md).
