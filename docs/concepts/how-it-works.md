<script setup>
import ConfigPicture from "../.vitepress/how-it-works/ConfigPicture.vue";
</script>

# How mcman works

`mcman` is basically a build tool for Minecraft servers. Like any other build tool, you write a config file, which we will call a Manifest, in a folder of your choice.

<ConfigPicture picture="target" />

A `target` in `mcman.kdl` is a folder mcman writes.

<ConfigPicture picture="use" />

`use` puts something into it.

<ConfigPicture picture="dir" />

What's inside `dir mods` goes into `mods/`.

<div class="pictures-side-by-side">
<ConfigPicture picture="file" />
<ConfigPicture picture="folder" />
</div>

`use folder` copies only what's inside the folder.

<ConfigPicture picture="targets" />

One `use` goes into both folders.

<ConfigPicture picture="side" />

`meta:side=client` keeps it out of the server.

<ConfigPicture picture="group" />

`a` goes into both folders, but `b` and `c` never leave their group.

<style>
.pictures-side-by-side {
	display: flex;
	flex-wrap: wrap;
	align-items: flex-start;
	gap: 0 24px;
}

.pictures-side-by-side figure.picture {
	--gutter: 36px;
}
</style>
