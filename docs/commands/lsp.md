# `mcman lsp`

A language server for `mcman.kdl`, over stdio. An editor starts it; you don't run it yourself.

| In the editor | What you get |
| --- | --- |
| While typing | Mistakes are underlined, all of them at once. Missing files, mods Modrinth doesn't have and versions that don't fit your Minecraft version follow a moment later. |
| On open and save | What [`mcman check`](./check.md) finds, under the `use` or `include` line the mod came from. |
| Completion | Node names, properties and their values, mods by name (Modrinth, CurseForge, Hangar, SpigotMC, GitHub), versions, files. |
| Hover | A mod's name, icon, description, version, sides and link. What a node or property means. |
| Beside a version | The version number behind an id, and `↑` with the newer one. |
| Quick fixes | Update, pin or unpin a mod, update them all, add what a mod needs. |
| Ctrl+click | A mod's page, or the file or folder written there. |
| Outline | Blocks as symbols, and folding. |

The editor never downloads or locks anything for the checks. If something in the file is not locked or downloaded yet, they are left out until `mcman check` or `mcman build` has run.

Formatting is not offered: the KDL formatter drops comments at the end of a line.

## VS Code

The extension is in `editors/vscode`. It is not published; build and install it:

```sh
cd editors/vscode
pnpm install
pnpm package
code --install-extension mcman-0.6.0.vsix
```

It starts `mcman` from `PATH`, or the one in the `mcman.path` setting.

## Other editors

Start `mcman lsp` for files named `mcman.kdl`.
