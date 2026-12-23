---
aside: false
pageClass: how-it-works
---

<script setup>
import PackDiagram from "../.vitepress/how-it-works/PackDiagram.vue";
</script>

# How mcman works

<PackDiagram :step="1" />

The `target` line makes `server/`, and `use` downloads Lithium into it. `platform` says which Minecraft and loader the jar has to be for.

<PackDiagram :step="2" />

Put the `use` line inside `dir mods` and the jar goes into `mods/`.

<PackDiagram :step="3" />

`use file` copies one of your own files. A `dir` can sit inside another.

<PackDiagram :step="4" />

`use folder` copies what's inside the folder. You don't get a `files/` in `server/`.

<PackDiagram :step="5" />

A second `target` gets the same lines. `pack/` is the modpack for players, and its `.pw.toml` only says where to download the jar.

<PackDiagram :step="6" />

`meta:side` keeps a line to the client or the server. `type=server` and `side=client` tell mcman which one each folder is.

<PackDiagram :step="7" />

Add a Paper server the same way and nothing builds. `platform paper` at the top counts for the pack too, and a packwiz pack can't be for Paper.

<PackDiagram :step="8" />

`group` puts a fence around lines and targets, so Lithium stays in `fabric`. `graves.zip` isn't in either fence and goes into all three folders.

<PackDiagram :step="9" />

`paper` gets what's in its own group and whatever is around that group. Nothing from inside `fabric`.

<PackDiagram :step="10" />

Pick a target to see only its lines and files.

<style>
.how-it-works .VPDoc .content-container {
	max-width: 912px;
}
</style>
