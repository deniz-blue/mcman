# `platform`

A `platform` line says what you're building for. mcman uses it to choose compatible Modrinth files and to fill in a pack's version list. It doesn't download any server software.

```kdl
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"
```

| Platform | Properties | Modrinth files it accepts |
| --- | --- | --- |
| `minecraft` | `version` | |
| `fabric` | `loader` | fabric |
| `quilt` | `loader` | quilt, fabric |
| `neoforge` | `loader` | neoforge |
| `forge` | `loader` | forge |
| `bukkit` | `build` | bukkit |
| `spigot` | `build` | spigot, bukkit |
| `paper` | `build` | paper, spigot, bukkit |
| `purpur` | `build` | purpur, paper, spigot, bukkit |
| `folia` | `build` | folia |
| `sponge` | `api` | sponge |
| `velocity` | `version`, `build` | velocity |
| `bungeecord` | `version`, `build` | bungeecord |

Everything except `velocity` and `bungeecord` also needs a `platform minecraft`.

For `minecraft`, `fabric`, `quilt`, `neoforge` and `forge`, leaving the version out (or writing `latest`) picks the newest one and records it in the lockfile.

A target can have each platform only once. To build for two Minecraft versions, put each in its own [group](../concepts/targets.md#groups).
