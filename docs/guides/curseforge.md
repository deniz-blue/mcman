# CurseForge

## Set up an API key

Get a key from the [CurseForge console](https://console.curseforge.com/).

```sh
export CURSEFORGE_API_KEY='…'    # single quotes
```

Or in [`config.toml`](/reference/config):

```toml
curseforge_api_key = '…'
```

## Start from a modpack

With the key set, point mcman at a CurseForge modpack zip, a file or a link:

```sh
mcman init project --from ./my-pack.zip
```

The mods become `use curseforge` lines, and the pack's own files are copied next to `mcman.kdl`. To build on top of a pack without copying it, [include it](/reference/include/curseforge).

## Make a modpack

<<< @/examples/target/curseforge.kdl{kdl}

`mcman build` writes `out/pack.zip`, ready to import in the CurseForge app or upload. Server-only mods are left out.

Anything that didn't come from CurseForge goes into the zip's `overrides`, and the build lists it. CurseForge may refuse an upload with mods in there.
