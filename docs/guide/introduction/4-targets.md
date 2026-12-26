# Targets

A target is where `mcman` outputs the files for your project. You use `target` nodes to define targets in your manifest. Each target has a name, a path, and a type.

Take this example manifest:

```kdl
platform minecraft version="1.21.1"
platform neoforge

dir "mods" {
	use modrinth create
}

target "my-server" path="./server" type="server"
```

The target is named `my-server`, and it will output files to the `./server` directory.

The target's type is `server`, which means that `mcman` will download Create's mod jar into the `./server/mods` directory.

## Target Types

`mcman` supports a few different target types. The type of a target determines how `mcman` outputs files to that target when building your project.

The following target types are currently supported:
- `server`, `client`, `files`: All download the files to the target's path. We will cover the differences between these types later in this guide.
- `packwiz`: Outputs a Packwiz modpack to the target's path. `mcman` will create a `pack.toml` file and `*.pw.toml` files where necessary.
- `mrpack`: Outputs a Modrinth modpack file such as `my-modpack.mrpack`.
- etc, check [the reference](../../reference/target/index.md) for the rest.
