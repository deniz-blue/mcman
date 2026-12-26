# mcman

Build Minecraft servers and modpacks from one file, `mcman.kdl`, and keep it in git.

```kdl
platform minecraft version="1.21.1"
platform fabric

dir mods {
	use modrinth lithium
	use modrinth modmenu meta:side=client
}

target server path="./server" type=server
target pack path="./pack" type=packwiz
```

`mcman build` puts the server's mods in `server/` and writes a packwiz pack to `pack/`. The versions it picked are recorded in `mcman.lock`.

- Mods and plugins from Modrinth, CurseForge, Hangar, SpigotMC, GitHub releases, Maven, Jenkins, plain URLs, your own files, or built from source
- Server and proxy jars from PaperMC, Fabric and Spigot
- packwiz, mrpack, CurseForge and packweave packs, both ways, and unsup manifests out

## Install

There are no releases yet. With [Rust](https://rustup.rs/) installed:

```sh
git clone --branch cardboard https://github.com/deniz-blue/mcman
cargo install --locked --path mcman/crates/mcman-cli
```

## Documentation

- [Guide](./docs/guide/introduction/1-installation.md)
- [`mcman.kdl` reference](./docs/reference/manifest.md)
- [Commands](./docs/reference/commands/build.md)

To read it as a site:

```sh
cd docs
pnpm install
pnpm docs:dev
```

Questions go to the [discord](https://discord.gg/2sbSsjZBeH).

## Reviews

> "faster than gradle builds"
- kuylar

> "makes even oracle linux usable"
- PureComedi

> "it's ok"
- null

> "I'm technically a contributor"
- Trash Panda
