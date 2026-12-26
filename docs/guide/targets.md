<script setup>
import OutputPicture from "../.vitepress/how-it-works/OutputPicture.vue";
</script>

# Targets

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
