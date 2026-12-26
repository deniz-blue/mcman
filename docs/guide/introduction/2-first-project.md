# First Project

This section of the guide will walk you through the most common way to use `mcman`, which is to create a **manifest**. A manifest is basically a configuration file that describes your Minecraft server, client, modpack, or any other Minecraft-related project.

The manifest file is named `mcman.kdl` and is written in [KDL](https://kdl.dev/). It's plaintext, like YAML or TOML, so you can edit it with any text editor.

You can either start by making an empty `mcman.kdl` file or use the

```bash
mcman init project
```

command to create one in the current folder.

## Converting existing modpacks

If you want to *convert* an existing modpack into a manifest, you can use the `mcman convert` command. This command supports various formats, including Modrinth, CurseForge, Packwiz, and Packweave.

```bash
mcman convert some-modpack.mrpack my-project/mcman.kdl
```

Keep in mind that you actually don't need to convert a modpack into a manifest. `mcman` supports *including* modpacks in a manifest! We cover this in [Including a modpack](../going-further/including.md).

## What's next?

When you have a manifest, you can now use a variety of commands. However, the most useful ones for you will be:

```bash
mcman build
```

for **building** your project. Building means downloading all the mods and putting them in the correct way as defined in the manifest.

Also, if you want to edit your manifest without using a text editor, you can use the

```bash
mcman edit
```

command to interactively edit your manifest in a terminal-based UI.

You can actually use `mcman edit` to edit more than just the manifest.

```bash
mcman edit some-modpack.mrpack
mcman edit some-packwiz-modpack/pack.toml
mcman edit <path to a supported format>
```

In the next parts of this guide, we will go over the main KDL nodes that you can use in your manifest and how to use them.
