# `mcman api`

Asks a service something and prints the answer as JSON. Handy in scripts and for finding version ids.

```sh
mcman api modrinth project <project>
mcman api modrinth versions <project> [--loader …] [--game-version …] [--featured true|false]
mcman api modrinth version <version>
mcman api modrinth version-of-file <sha1 or sha512>
mcman api mojang versions
mcman api fabric loaders
mcman api quilt loaders
mcman api forge promotions
mcman api neoforge versions [--xml]
mcman api maven metadata <repository> <group> <artifact> [--xml]
mcman api jenkins build <url> <job> [build]
mcman api spigot version <minecraft>
```

`neoforge` and `maven` serve XML. `--xml` prints it as it came.

```sh
mcman api modrinth versions sodium --loader fabric --game-version 1.21.1
```
