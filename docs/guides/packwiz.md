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

## Keeping what a pack says

`init --from` and `include packwiz` keep each metafile's name, the name players see, its Modrinth or CurseForge update details and whether the mod is optional. `packwiz update` works on the pack you export, and your flavors still match. You can set the same yourself.

```kdl
use modrinth sodium meta:display-name="Sodium"
use modrinth iris meta:metafile="shaders"
use modrinth lithium meta:optional=#true meta:on-by-default=#true
```

CurseForge mods are written the way packwiz writes them, so an updater downloads them from CurseForge itself.
