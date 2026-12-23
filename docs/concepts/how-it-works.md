<script setup>
import OutputPicture from "../.vitepress/how-it-works/OutputPicture.vue";
</script>

# How mcman works

`mcman` is basically a build tool for Minecraft servers. Like any other build tool, you write a config file named `mcman.kdl`, which we will call a Manifest, in a folder of your choice.

The manifest describes what servers, modpacks or whatever you want to set up.

## Addons

An addon is a collection of files that `mcman` acquires.

```kdl
use modrinth create
use download "https://example.com/plugin.jar"
use jenkins "https://ci.example.com" job="MyPlugin" artifact="MyPlugin-*.jar"
use fabric loader="0.16.10" installer="1.0.1"
use hangar ViaVersion version="5.13.2"
```

Usually, each addon will produce a single file, but some addons may produce multiple files.

<OutputPicture picture="addons" />

## Targets

Each manifest defines one or more targets. A target is basically what `mcman` should output. `mcman` can output files for the server or the client, or it can output a modpack for distribution.

Take this example manifest:

```kdl
dir "mods" {
	use modrinth create
}

target "my-server" path="./output/server" type="server"
```

It defines a single target named `my-server`. The target is of type `server`, which means that `mcman` will output files for a Minecraft server. The output files will be placed in the folder `./output/server` relative to the manifest.

The Create mod will be downloaded into the `mods` folder, which is a subfolder of the output folder.

<OutputPicture picture="server" />

However, if you want to output a modpack instead of a server, you can do this:

```kdl
dir "mods" {
	use modrinth create
}

target "my-modpack" path="./output/modpack" type="packwiz"
```

Which will generate a [Packwiz](https://packwiz.infra.link) modpack in the `./output/modpack` folder.

<OutputPicture picture="modpack" />

## Groups

Lets say you have two servers with different modpacks, but they share some common mods. The `target` node only includes addons and packages that are defined in the same and parent scopes. So if you want to share some common mods between two servers, you can use a `group` node:

```kdl
dir "mods" {
	use modrinth create
}

group red {
	dir "mods" {
		use modrinth farmers-delight
	}

	target "red-server" path="./output/red-server" type="server"
}

group blue {
	dir "mods" {
		use modrinth create-aeronautics
	}

	target "blue-server" path="./output/blue-server" type="server"
}
```

This manifest defines two groups, `red` and `blue`. Each group has its own target, but they both share the `mods` folder defined in the parent scope. This means that both servers will have the Create mod, but the red server will also have Farmer's Delight, while the blue server will have Create Aeronautics.

<OutputPicture picture="groups" />

## Including

If you have an existing modpack, you can include it in your manifest using the `include` node.

```kdl
include packwiz "https://example.com/pack/pack.toml"
```

That's kinda it. `mcman` can work with packwiz, mrpack, curseforge modpacks, packweave, unsup, and more.
