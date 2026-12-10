# mcman

mcman builds Minecraft servers and modpacks from one file, `mcman.kdl`.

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

- [Installation](./installation.md)
- [Getting started](./concepts/getting-started.md)
- [`mcman.kdl` reference](./reference/manifest.md)
