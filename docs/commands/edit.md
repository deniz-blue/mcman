# `mcman edit`

Add and change mods in the terminal. It opens `mcman.kdl`, a packwiz `pack.toml`, or a folder holding one. `mcman` alone does the same in such a folder.

```sh
mcman edit                          # this folder
mcman edit ~/packs/neko/pack.toml   # another pack
```

The pack is the top row, with its folders and mods under it. A small `C` or `S` after a name means client only or server only. The first line says where you are, and you can click any part of it to go there. `esc` and `backspace` go back one screen.

| Key | Does |
| --- | --- |
| `a` | Add |
| `u` | Update |
| `d` | Remove |
| `m` | Pick up, then put down with `m` or `enter` |
| `s` | Choose a side, for the marked rows if there are any |
| `space` | Mark several |
| `enter` | Opens [a mod's page](#a-mod-s-page), a file, or the details of anything else |
| `e` | Edit a file in `$EDITOR` |
| `/` | Filter |
| `ctrl+z` | Undo |
| `w` | Save, after showing what changes |
| `,` | Settings |
| `?` | All keys |

The mouse works too: click to select, double click to open, click an arrow to fold, scroll with the wheel.

Nothing is written before `w`. If the file changed on disk while you had it open, those changes stay and yours go on top. If both changed the same line, it won't save.

A `mcman.kdl` with mistakes still opens. Lines that can't be read are marked ❌, and opening one of them, or the pack, says why. You can't make a change that adds another mistake. With a syntax error, such as a brace left open, you have to fix that before changing anything.

## Adding

`a` opens a page with the places to add from across the top, a search field under them and the results below. `↑` `↓` move between the three, and `←` `→` choose the place. Start typing wherever you are and it goes into the search field. While that's empty you get the most downloaded mods for your Minecraft version and loader.

| Source | What you type |
| --- | --- |
| Modrinth, CurseForge, Hangar | A name |
| GitHub | `owner/repository` or some words, then pick a release and a file |
| Maven | `group:artifact`, and a repository address if it isn't Maven Central |
| download | A link to a file |
| use file, use folder | A path from the pack's folder |
| PaperMC, Fabric | Nothing, pick the server jar |

You only see the sources your pack can use. packwiz packs can't take files or folders, Hangar and PaperMC show up for plugin servers, and CurseForge needs [a key](../guides/curseforge.md). Paste a link and it switches to the right source.

`enter` on a result from Modrinth, CurseForge, Hangar or GitHub opens [what the site says about it](#project-pages). **Add** on that page, or `a`, carries on to adding it. Other results skip the page and show what will be added: the version, what comes with it, the folder and the side. `enter` again adds it.

`alt+enter` adds straight from the list, so you can add several in a row. On a GitHub repository it opens the releases.

The first line shows which folder it goes into. Change that with `ctrl+t` or by clicking it.

## A mod's page

`enter` on a `use` line opens a page with what your pack says about it, one row each. `enter` on a row changes it or opens it.

| Row | `enter` |
| --- | --- |
| version | Lists the versions that fit your pack, with changelogs. A dot marks yours, and `enter` uses the highlighted one |
| side | Goes from client to server to both |
| folder | Moves it |
| needed by | Opens the mod that needs this one |
| Modrinth page, GitHub page and so on | Opens [what the site says](#project-pages) |
| Remove | Takes it out of the pack |

The other rows depend on where the line gets its file: `asset` for GitHub, `job` and `artifact` for Jenkins, `from`, `path`, `url` and `overwrite` for a file of your own. `enter`, type, `enter` again. Leave it empty to take it off the line. A dim value is what you get without writing one.

`s` side, `m` move, `d` remove, `u` update and `e` edit work from any row. A line with a mistake shows what's wrong, and Remove.

## Project pages

What the site says about a mod: its icon, name, authors, downloads and likes, then the description (the README on GitHub), categories, client or server support and license. It's for reading. The only things here that change your pack are **Add**, for a mod you're still adding, and `enter` on a version.

| Tab | Shows |
| --- | --- |
| About | The description |
| Versions | The versions that fit your pack. `enter` uses one. GitHub lists every release, whatever Minecraft version it's for |
| Gallery | Screenshots. `←` `→` turns them |
| Links | Its web page, source, wiki and so on. `enter` opens one in your browser |

`←` `→` switch tabs. `↓` goes into the tab you're on, and `↑` from its top brings you back. **Add** is one `↑` above the tabs. Tabs with nothing in them are left out. `o` opens the mod's web page.

Pictures are sharp in kitty and other terminals that can show images, and blocky elsewhere. Downloaded ones are kept, up to 150 MB.

## Folders on disk

A `use folder "files"` row reads `./files/*`, because the things inside `files` are copied without the folder around them. Unfold the row with `l` or `→` to see them. They aren't lines in `mcman.kdl`, so you can't move or remove them here.

## Comments

Removing or moving a line takes the comment above it, if that line stands alone. A comment above several lines is a heading and stays put. So does a line you've commented out.

## Settings

`,` lists them. They're saved in `tui.toml`, next to mcman's [`config.toml`](../reference/config.md).

| Setting | Choices |
| --- | --- |
| icons | Images, Emoji, Nerd Font, Plain (letters and words only) |
| images | on, off |
| versions | The version number, or what `mcman.kdl` says |
| sort | In file order, or by name (the file stays as it is) |
| add from | The source `a` starts on |
| show changes before saving | on, off |
| mouse | on, off |

With Images icons, each mod has its own icon after its name. That's the default in kitty and other terminals that can draw them; everywhere else it's Emoji.
