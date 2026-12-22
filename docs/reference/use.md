# `use`

A `use` line adds one thing. Inside a [`dir`](./manifest.md#dir), it goes in that folder.

## `modrinth` {#modrinth}

```kdl
use modrinth sodium
use modrinth sodium version=beta
use modrinth modmenu loader=fabric
```

The argument is the project's slug or id. This needs at least one [platform](./platforms.md).

- Without `version` you get the newest release that fits your platforms. `version=beta` or `version=alpha` allow those too. A version id or version number picks exactly that one.
- `loader=` asks for another loader's file, such as a Fabric mod on NeoForge, a resource pack (`loader=minecraft`) or a shader (`loader=iris`).
- `files="a.jar b.jar"` picks files of a version by name. By default you get its main file.

## `download` {#download}

```kdl
use download "https://example.com/plugin.jar"
use download "https://example.com/latest" path="plugin.jar"
```

`path` is the file name to save as; without it, the end of the URL is used. Add `sha1`, `sha256` or `sha512` to have the download checked.

## `file` and `folder` {#file}

Your own files, relative to `mcman.kdl`. They are read on every build.

```kdl
use file "./server.properties"
use file "./configs/paper-global.yml" path="paper-global.yml"
use folder "./config"
```

`folder` copies what is inside the folder, not the folder itself.

`url=` on a `file` says where the same file can be downloaded. A `packwiz` target then points at the URL and doesn't ship a copy.

## `jenkins` {#jenkins}

```kdl
use jenkins "https://ci.example.com" job="MyPlugin" artifact="MyPlugin-*.jar"
```

Takes the last successful build, or `build=123`. `artifact` is a file name pattern, needed when a build has more than one file.

## `spigot` {#spigot}

```kdl
use spigot
```

Runs Spigot's BuildTools with `java` and adds the resulting `spigot-<version>.jar`. The version comes from `platform minecraft`, or `version=`. `build=` picks a particular Spigot build.

## `papermc` {#papermc}

```kdl
use papermc paper
use papermc velocity
use papermc paper version="1.21.1" build=132
```

A server or proxy jar from PaperMC: `paper`, `folia`, `velocity` or `waterfall`.

- `version=` is a version of the project. Without it, Paper, Folia and Waterfall take the `platform minecraft` version, and Velocity takes its newest version with a stable build.
- `build=` picks a build by number. Without it you get the newest stable one. A new Minecraft version often has only alpha builds for a while, and those need `build=`.
- `build=` on `platform paper`, `folia` or `velocity` counts too.

## `fabric` {#fabric}

```kdl
use fabric
use fabric loader="0.16.10" installer="1.0.1"
```

Fabric's server launcher jar. It needs `platform minecraft`. The loader is `loader=`, else the one on `platform fabric`, else the newest stable one. The installer is `installer=`, else the newest stable one.

It goes into every target that has the entry, so add `meta:side=server` if a pack is built from the same list.

## `hangar` {#hangar}

```kdl
use hangar ViaVersion
use hangar ViaVersion version="5.13.2"
```

A plugin from Hangar, by its name. This needs a platform: Paper, Purpur, Folia, Spigot or Bukkit take the Paper file, Velocity its own, and BungeeCord the Waterfall one.

Without `version` you get the newest one on the Release channel that fits, checked against `platform minecraft` on Paper. Anything on another channel needs `version=`. A version that Hangar only links to, without hosting the file, can't be fetched.

## `github` {#github}

```kdl
use github "ViaVersion/ViaVersion"
use github "EssentialsX/Essentials" tag="2.22.1" asset="EssentialsX-*.jar"
```

A file from a release of a public GitHub repository. Without `tag` you get the latest release, which is never a draft or a pre-release. `asset` is a file name pattern, needed when a release has more than one file.

GitHub only allows a few lookups an hour without a [token](./config.md).

## `maven` {#maven}

```kdl
use maven org.xerial sqlite-jdbc
use maven io.papermc.paper paper-api repository="https://repo.papermc.io/repository/maven-public" version="1.21.1-R0.1-SNAPSHOT"
```

A file from a Maven repository: the group, then the artifact. Without `repository=` it's Maven Central, and without `version` you get the newest release there. `classifier=` picks a variant such as `all`, and `extension=` something other than a `jar`. A `-SNAPSHOT` version gets its newest upload, and keeps it until `mcman update`.

## `curseforge` {#curseforge}

```kdl
use curseforge jei
use curseforge jei version=beta
use curseforge "238222" version="5846880"
```

The argument is the project's slug or id. It needs an [API key](./config.md#curseforge), which goes in your own settings and never in the project.

Without `version` you get the newest release for your `platform minecraft`, and for mods, your loader. `version=beta` or `version=alpha` allow those too, and a file id picks exactly that file. Some authors don't allow downloads outside CurseForge, and mcman can't fetch those.

## `git` {#git}

Fetches a repository as input for a [`package`](./package.md).

## Any entry

| Property | Meaning |
| --- | --- |
| `meta:side=client` / `server` | Only for that side |
| `meta:overwrite=#true` | Overwrite the file even if it was changed by hand |
| `meta:overwrite=#false` | In a `packwiz` pack, keep the player's own version of the file |
