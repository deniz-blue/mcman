# What is `mcman`?

How I'd like to describe it is that it's basically a swiss army knife for Minecraft servers and modpacks. Here's a few things you can do using `mcman`:

- Create a Minecraft server or modpack using a manifest file called `mcman.kdl`
- Convert between different modpack formats (Modrinth, CurseForge, Packwiz, Unsup, Packweave, etc.)
- Browse Modrinth from your terminal and download modpacks or mods
- Have your server build plugins from source
- Create proxy-based Minecraft server networks with shared configuration, plugins, mods
- Fork a modpack and add mods on top while being able to update the base modpack when it gets updated

`mcman` initially started off as a tool for strictly managing Minecraft servers using a config file, but it has evolved through rigorous redesigning.

I'd like to thank all the existing projects that have inspired me to create `mcman`, including [Packwiz](https://github.com/packwiz/packwiz), [Modrinth](https://modrinth.com/), [Unsup](https://git.sleeping.town/exa/unsup). Honorable mentions to [Packweave](https://github.com/packweavers/packweave) (it just popped up some time ago but it's a nice project).

## What `mcman` is *not*

`mcman` is simply a tool that works with files and folders. It **does not** actually **run** Minecraft. For that, you can use a launcher for clients or any server wrapper such as Docker or Pterodactyl.
