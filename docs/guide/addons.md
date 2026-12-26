<script setup>
import OutputPicture from "../.vitepress/how-it-works/OutputPicture.vue";
</script>

# Addons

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

## Where they come from

<!-- use modrinth, curseforge, hangar, github, … -->

## Pick a version

## Client only, server only

<!-- meta:side -->

## Your own files

<!-- use file, use folder, meta:overwrite=#false -->
