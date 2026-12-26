# Groups

A manifest can have multiple targets. But lets say you are trying to have a target of both `type=packwiz` and `type=server`:

```kdl
platform minecraft version="1.20.1"
use neoforge

dir "mods" {
	use modrinth create
}

target "my-server" path="./server" type="server"
target "my-modpack" path="./modpack" type="packwiz"
```

In this case, both the modpack and server will include the neoforge server jar (`use neoforge`) - we don't want that. We want the server to include the server jar, and the modpack to not include the server jar. This is where **groups** come in.

Groups allow setting boundaries for nodes in a manifest.

```kdl
platform minecraft version="1.20.1"

dir "mods" {
	use modrinth create
}

group "server" {
	use neoforge
	target "my-server" path="./server" type="server"
}

target "my-modpack" path="./modpack" type="packwiz"
```

A `target` will only include nodes that are in the same group and all parent groups. In this case, the `my-server` target will include the `use neoforge` node, but the `my-modpack` target will not include it.

With groups you can achieve more complex setups:

- You can have multiple modpacks or servers that share the same base mods
- You can easily create a proxy-based Minecraft network with shared config files and plugins
- You can have multiple variants of a modpack that share the same base mods, but have different addons or configs
