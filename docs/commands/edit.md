# `mcman edit`

Opens a pack in the terminal. It takes `mcman.kdl`, a packwiz `pack.toml`, or a folder holding one. `mcman` alone does the same in such a folder.

```sh
mcman edit
mcman edit ~/packs/neko/pack.toml
```

The pack is the top row of the tree, with its folders and entries under it. The first line says where you are; click any part of it to go there. `esc` and `backspace` go back one screen.

| Key | Does |
| --- | --- |
| `a` | Add |
| `u` | Update |
| `d` | Remove |
| `m` | Pick up, then put down with `m` or `enter` |
| `s` | Side, of the marked entries if there are any |
| `space` | Mark several |
| `enter` | Details of an entry, preview of a file |
| `e` | Edit a file in `$EDITOR` |
| `/` | Filter |
| `ctrl+z` | Undo |
| `w` | Save, after showing what changes |
| `,` | Settings |
| `?` | All keys |

The mouse works too: click to select, double click to open, click the arrow to fold, scroll with the wheel.

Nothing is written before `w`. Files changed on disk since they were opened keep those changes, and yours go on top; a change to the same lines is refused.

## Adding

`a` opens a search field. An empty one lists the most downloaded mods for the pack's version and loader. `tab` switches where to add from:

| Source | What you type |
| --- | --- |
| Modrinth, CurseForge, Hangar | A name |
| GitHub | `owner/repository` or words, then pick a release and a file |
| Maven | `group:artifact`, and a repository address if it is not Maven Central |
| URL | A link to a file |
| file, folder | A path from the pack's folder |
| PaperMC, Fabric server | Nothing, pick the server jar |

Only the sources the pack can hold are offered. A packwiz pack takes what a metafile can say, so no files or folders. Hangar and PaperMC show up for plugin servers. CurseForge needs [a key](../reference/config.md#curseforge). A pasted link picks its source and opens its page.

`enter` on a result shows what would be added: the version, what comes with it, the folder and the side. `enter` again adds it. `alt+enter` adds from the list without opening. Either way you are back at the results, so you can add several.

The folder is in the first line. Change it with `ctrl+t` or by clicking it.

In `mcman.kdl`, an added mod gets `meta:side` when its side differs from the one its `dir` passes down. Updating an entry that pins a `version=` changes the pin; for the others only `mcman.lock` changes. In a packwiz pack the metafile, `index.toml` and `pack.toml` change.

## Folders on disk

A `use folder` row unfolds to the files it copies, read when you open it. Those rows are not lines in `mcman.kdl`, so they can't be moved or removed.

## Comments

Removing or moving an entry takes the comment above it if the entry stands alone. A comment above a run of entries is a heading and stays where it is. So does an entry you commented out.

## Settings

`,` lists them. They are saved in `tui.toml`, next to mcman's [`config.toml`](../reference/config.md).

| Setting | Choices |
| --- | --- |
| icons | Emoji, Nerd Font, Plain (ASCII and words) |
| versions | The number, or what `mcman.kdl` says |
| sort | File order, or by name (the file is not reordered) |
| add from | The source `a` starts on |
| show changes before saving | on, off |
| mouse | on, off |
