# Import

An existing mrpack, packwiz or packweave pack can be used in two ways:

- [`include`](#include) it, to build on top of a pack that is maintained somewhere else.
- [`mcman init project --from`](#init-from) it, to take it over and edit its contents yourself.

## `include` {#include}

An `include` line in `mcman.kdl` adds a pack's files to your targets. It takes a path or a URL:

```kdl
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"

include packwiz "https://example.com/pack/pack.toml"

target "server" path="./server" type="server"
```

- The pack's platforms are not added to yours. Declare them in `mcman.kdl`.
- To change one of the pack's files, add your own at the same path. [Yours wins](../concepts/targets.md#two-files-at-one-path).
- Client-only files are left out of a `server` target, and server-only files out of a `client` target.
- The lockfile pins what was found. `mcman update` reads the pack again.
- A checksum such as `sha256="…"` makes mcman verify the file you pointed at.

### `include mrpack` {#mrpack}

Takes a `.mrpack` file:

```kdl
include mrpack "./my-pack.mrpack"
```

- Reads the downloads in `modrinth.index.json`, with their sides.
- Reads `overrides/`, `client-overrides/` and `server-overrides/`. Where a side's folder and `overrides/` have the same file, that side gets its own.

### `include packwiz` {#packwiz}

Takes a pack's `pack.toml`:

```kdl
include packwiz "../my-pack/pack.toml"
```

- Each `.pw.toml` becomes a download with its side. Other indexed files are copied.
- A `.pw.toml` that downloads through CurseForge needs a [CurseForge API key](../reference/config.md#curseforge).
- Not kept: the `name` and `[update]` of each `.pw.toml`, so a `packwiz` target built from the include won't have them.

### `include packweave` {#packweave}

Takes a pack's `modpack.json`:

```kdl
include packweave "../my-pack/modpack.json"
```

- Reads what `index.json` lists: `content/` files, `overrides/` and top-level `.md` files. Disabled content isn't listed, so it's skipped.
- Each content file uses its preferred source. One with no download URL, such as a `local` source, is an error.
- Not kept: `explicit` and `dependents`, `pinned`, `versionNumber`, other sources, `channel`, `.packweaveunlock`, the names of non-Modrinth content, and a custom `datapacks` folder (exporting again puts those datapacks in `overrides/`).

## `mcman init project --from` {#init-from}

Writes a new `mcman.kdl` that lists everything in the pack:

```sh
mcman init project --from ../my-pack/pack.toml
mcman init project my-server --from https://example.com/pack.mrpack
```

A source ending in `.mrpack` is read as an mrpack, one ending in `modpack.json` as packweave, and anything else as packwiz.

- The pack's platforms, name and version are written out.
- Modrinth files become `use modrinth <project> version=<id>`. A version made for another loader also gets `loader=`, which covers resource packs, shaders and Fabric mods run on another loader. Other downloads become `use download`.
- Client-only and server-only entries are grouped under `dir . meta:side=client` or `meta:side=server`.
- Configs and other files are copied into `files/`, `client-files/` and `server-files/`.
- One target is added, of the same type as the source, writing to `./out/pack`.
- `.mcman.state.json` is added to `.gitignore`.
- Nothing is written if `mcman.kdl` or one of those three folders already exists.
