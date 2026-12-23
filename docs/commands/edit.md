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
| `enter` | A mod's page, details of another entry, preview of a file |
| `e` | Edit a file in `$EDITOR` |
| `/` | Filter |
| `ctrl+z` | Undo |
| `w` | Save, after showing what changes |
| `,` | Settings |
| `?` | All keys |

The mouse works too: click to select, double click to open, click the arrow to fold, scroll with the wheel.

Nothing is written before `w`. Files changed on disk since they were opened keep those changes, and yours go on top; a change to the same lines is refused.

A `mcman.kdl` with mistakes still opens. The rows mcman cannot read are marked ❌, their details and the pack's say why, and a change is refused only if it would add a mistake. With a syntax error, such as a brace left open, nothing can be changed until it is fixed.

## Adding

`a` opens a search field. An empty one lists the most downloaded mods for the pack's version and loader. `tab` switches where to add from:

| Source | What you type |
| --- | --- |
| Modrinth, CurseForge, Hangar | A name |
| GitHub | `owner/repository` or words, then pick a release and a file |
| Maven | `group:artifact`, and a repository address if it is not Maven Central |
| download | A link to a file |
| use file, use folder | A path from the pack's folder |
| PaperMC, Fabric | Nothing, pick the server jar |

Only the sources the pack can hold are offered. A packwiz pack takes what a metafile can say, so no files or folders. Hangar and PaperMC show up for plugin servers. CurseForge needs [a key](../reference/config.md#curseforge). A pasted link picks its source and opens what it points at.

`enter` on a Modrinth result opens [the mod's page](#project-pages), where `a` leads on to what would be added. On results from other sources `enter` goes there straight away: the version, what comes with it, the folder and the side. `enter` again adds it. `alt+enter` adds from the list without opening anything, so you can add several.

The folder is in the first line. Change it with `ctrl+t` or by clicking it.

In `mcman.kdl`, an added mod gets `meta:side` when its side differs from the one its `dir` passes down. Updating an entry that pins a `version=` changes the pin; for the others only `mcman.lock` changes. In a packwiz pack the metafile, `index.toml` and `pack.toml` change.

## Project pages

`enter` on a Modrinth entry or search result opens its page: icon, authors, downloads, licence, sides, links and the description with its pictures. `tab` moves between these:

| Section | What it holds |
| --- | --- |
| About | The description |
| Gallery | The pictures, `←` `→` to turn them, `enter` to enlarge |
| Versions | Those for the pack's Minecraft version and loader, with changelogs. `enter` takes one |
| Needs | What it depends on and what in the pack depends on it. `enter` opens that page |

A section with nothing in it is not listed. `a` adds, `u` updates, `d` removes, `o` opens the project in your browser. Taking a version for a mod that is not in the pack adds it with that `version=`.

Pictures are drawn with the kitty graphics protocol, Sixel or iTerm2's, whichever the terminal answers to, and with half blocks otherwise. They are kept in mcman's HTTP cache, at most 150 MB of them.

## Folders on disk

A `use folder "files"` row reads `./files/*`, because what is inside `files` lands where the line is, without the folder around it. It unfolds to those files, read when you open it. Those rows are not lines in `mcman.kdl`, so they can't be moved or removed.

## Comments

Removing or moving an entry takes the comment above it if the entry stands alone. A comment above a run of entries is a heading and stays where it is. So does an entry you commented out.

## Settings

`,` lists them. They are saved in `tui.toml`, next to mcman's [`config.toml`](../reference/config.md).

| Setting | Choices |
| --- | --- |
| icons | Emoji, Nerd Font, Plain (ASCII and words) |
| images | on, off |
| versions | The number, or what `mcman.kdl` says |
| sort | File order, or by name (the file is not reordered) |
| add from | The source `a` starts on |
| show changes before saving | on, off |
| mouse | on, off |
