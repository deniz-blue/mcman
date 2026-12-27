# Addons

An addon is basically a collection of files that you want to include in your project. Addons can be mods, plugins, or any other files.

Addons are defined in the manifest using the `use` node. The first argument is the type of addon, and the rest are arguments that are specific to that addon type.

```kdl
use modrinth create
use download "https://example.com/plugin.jar"
use jenkins "https://ci.example.com" job="MyPlugin" artifact="MyPlugin-*.jar"
use fabric server loader="0.16.10" installer="1.0.1"
use hangar ViaVersion version="5.13.2"
```

Usually, each addon will produce a single file, but some addons may produce multiple files.

<OutputPicture picture="addons" />

You can view the [reference for all the addons](../../reference/use/index.md) that are currently supported by `mcman`.

## Folders

As usual, mods go into the mods folder, and resource packs go into the resourcepacks folder. Addons themselves do not define where the files go. You will need to use the `dir` node to create directories to put addons in.

```kdl
dir "mods" {
	use modrinth create
	use modrinth create-aeronautics
	use modrinth farmers-delight
}
```

Directories can be nested, so you can create subdirectories if you want.

```kdl
dir "plugins" {
	use file "./files/some-plugin.jar"
	dir "some-plugin" {
		dir "addons" {
			use file "./files/some-addon.jar"
		}
	}
}

dir "resourcepacks" {
	use modrinth example-resourcepack
}
```
