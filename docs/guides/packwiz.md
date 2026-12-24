# Give players updates with packwiz

<<< @/examples/target/packwiz.kdl{kdl}

`mcman build`, put the `pack` folder on a web server and point your updater at its `pack.toml`.

[Make a Prism or MultiMC instance](./instance.md) that does it.

## unsup

Put your `unsup.toml` in the pack and say which unsup your players run. The exported pack gets the file and the line unsup needs to read it.

```kdl
meta unsup="1.2.7"
use file "./unsup.toml"
```

Flavors are matched by metafile name, and the build warns about any that match nothing. `init --from` and `include packwiz` keep both.

## Metafiles and optional mods

Both keep the names of the pack's metafiles, so its flavors still match, and its optional mods stay optional. You can set the same yourself.

```kdl
use modrinth sodium meta:metafile="sodium-extra"
use modrinth iris meta:optional=#true meta:on-by-default=#true
```
