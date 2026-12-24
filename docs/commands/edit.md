# `mcman edit`

Change your pack in the terminal. It opens `mcman.kdl`, a packwiz `pack.toml`, or a folder holding one.

```sh
mcman edit                          # this folder
mcman edit ~/packs/neko/pack.toml   # another pack
```

The pack is the top row. Under it is everything in your pack file, in the order it's written: platforms, folders, groups, targets and mods. A small `C` or `S` after a name means client only or server only. The first line says where you are, and you can click any part of it to go there.

| Key | Does |
| --- | --- |
| `↑` `↓` | Move |
| `→` `←` | Unfold, fold |
| `enter` | Unfolds or folds a row with things inside, opens anything else |
| `e` `tab` | Edits the row, [on its page](#pages) |
| `a` | Add here |
| `del` | Delete |
| `F2` | Rename |
| `alt+↑` `alt+↓` | Move the row up or down, and into or out of a folder or group |
| `ctrl+s` | Save, after showing what changes |
| `ctrl+z` | Undo |
| `/` | Find |
| `esc` | Back one screen |

And a few more:

| Key | Does |
| --- | --- |
| `+` `d` `r` `w` | The same as `a`, `del`, `F2` and `ctrl+s` |
| `A` | Add an addon: straight to [where from](#addons) |
| `m` | Picks up a row to carry it far. Put it down with `m` or `enter` |
| `space` | Mark several |
| `p` | [Play](#playing-and-building) a client target |
| `b` | [Build](#playing-and-building) a target |
| `-` `=` | Fold all, unfold all |
| `:` `ctrl+p` | [Commands](#commands) |
| `,` | Settings |
| `q` | Quit |
| `?` | All keys |

An underlined letter in a word is its key, on the buttons and at the bottom of the screen.

The mouse works too: click to select, double click for `enter`, click an arrow to fold, scroll with the wheel.

Nothing is written before you save, and quitting with changes asks whether to save them. If the file changed on disk while you had it open, those changes stay and yours go on top. If both changed the same line, it won't save.

A `mcman.kdl` with mistakes still opens. Lines that can't be read are marked ❌, and opening one of them, or the pack, says why. You can't make a change that adds another mistake. With a syntax error, such as a brace left open, you have to fix that before changing anything.

## Commands

`:` or `ctrl+p` lists what you can do where you are, each with its key. Type to narrow the list, then press `enter` or click one. `esc` closes it.

Some have no key: **Update all**, **Check** (the same as [`mcman check`](check.md)), **Fold others** (folds everything but the way to your row), **Open target folder**, **Reload from disk** and **Open manifest in editor**. The last two are only there when nothing is unsaved.

## Adding

`a` opens a small menu at the row with what can go there: an addon, a folder, a group, a target, a platform or an include. Press the underlined letter of one, move to it and press `enter`, or click it. An addon then asks where it's from. The addon comes first and Modrinth does too, so `a` `a` `enter` gets you to its search. `esc` or a click outside closes the menu.

A folder or a group is typed into a new row of the tree, where it will be. Folder names are suggested under the row: `↑` `↓` pick one, `tab` fills it in, and `enter` creates what you typed, or the picked one if you moved to it or typed nothing. A target, platform or include first asks which kind. A target then gets its name and build folder from that, with the name open to change. An include asks for its path or URL. A platform is added without a version, so it follows the latest.

Everything else about the new row is set on its page. `esc` or a click outside leaves without adding it, and one `ctrl+z` takes an addition back.

## Playing and building

A target's page has a **Build** button, and a client target also has **Play and edit**. `b` and `p` do the same from the tree.

**Play and edit** runs the pack in a Prism Launcher instance ([what you need](../guides/play.md)). The first time, it asks which one: pick an instance or make a new one. Start typing to search. Instances for another Minecraft version or loader are under **other versions**. The pick is remembered for the target, and `›` next to the instance's name changes it.

**Launch** builds the target into that instance and starts it, leaving the target's own build folder alone. If the instance already has mods or configs of its own, you're asked whether to keep them or replace them with the pack's. Replaced files go to `mcman-backups` inside the instance. If Prism goes quiet and no game appears, it says the game did not start.

While the game runs you can **Kill** it (`K`) or **Restart** it. Under the buttons is what changed in the instance since it was built: mods added, deleted or updated, and edited files. Tick what you want with `space` or a click, and **Pull** puts it into the pack. What the instance had before you first played in it stays unticked until it changes. If launching again would undo changes you haven't pulled, they're shown first, with **Pull** and **Play anyway**.

With unsaved edits, playing or building saves them first, the same way `ctrl+s` does.

## Addons

`a` `a`, `A` or **Add addon** open a menu of the sources your pack can use. Picking one opens its page, with a field at the top and the results below. `↑` `↓` move between the two, and typing goes into the field. `esc` goes back to the menu. While the field is empty, Modrinth, CurseForge and Hangar show the most downloaded mods for your Minecraft version and loader, and SpigotMC its most downloaded plugins.

| Source | What you type |
| --- | --- |
| `modrinth`, `curseforge`, `hangar`, `spigot` | A name |
| `github` | `owner/repository` or some words, then pick a release and a file |
| `maven` | `group:artifact`, and a repository address if it isn't Maven Central |
| `download` | A link to a file |
| `file`, `folder` | A path from the pack's folder, or pick from the list |
| `papermc`, `fabric` | Nothing: `enter` takes the server jar |

packwiz packs can't take files or folders, `hangar`, `spigot` and `papermc` show up for plugin servers, `fabric` for Fabric ones, and CurseForge needs [a key](../guides/curseforge.md). Paste a link and it switches to the right source.

`enter` on a result from Modrinth, CurseForge, Hangar, SpigotMC or GitHub opens [what the site says about it](#project-pages). In a window 110 columns or wider that's already there, right of the results, for the one you're on: `enter` or a click moves into it, and `esc` or a click on the results moves back. GitHub allows sixty requests an hour without a [token](../reference/config.md), so without one its page only loads once you open it. **Add** on the page, or `a`, carries on to adding it. Other results skip the page and show what will be added: the version, what comes with it, the folder and the side. `enter` again adds it.

`alt+enter` adds straight from the list, so you can add several in a row. On a GitHub repository it opens the releases.

The first line shows which folder it goes into. Change that with `ctrl+t` or by clicking it.

## Pages

Every row has a page. The boxes at the top are what you can write on that line, then come the buttons, then what's only there to read or open. In a window 110 columns or wider, the page of the row you're on is already there, right of the tree. `e` or `tab` moves into it, as does `enter` or `→` on a row with nothing inside, and `esc` or `tab` moves back. You can click in it without moving there first. The lists for a version or a folder open in the same place, with the tree still showing. In a narrower window the page takes the whole screen.

`enter` on a box changes it: type and `enter` again, or pick from the small list that opens. Boxes marked `▾` have a list. Leave a typed box empty to take it off the line. A dim value is what you get without writing one. `→` and `←` move between buttons, and a button's underlined letter presses it from anywhere on the page, unless you're typing.

**Delete** says what goes with it, and **Move** is there when there's somewhere else to go. A target lists everything that ends up in it, including from the groups around it, and `enter` opens one. The pack's page has its name and version, and **update all** when something has a newer version.

## A mod's page

| | `enter` |
| --- | --- |
| version | Lists the versions that fit your pack, with changelogs. A dot marks yours, and `enter` uses the highlighted one |
| side | Picks inherit, client, server or both. `s` does the same, here and in the tree |
| update to | Takes the newer version |
| Move | Lists the other places in the pack to move it to |
| Delete | Takes it out of the pack. `d` or `del` |
| from | Opens [what the site says](#project-pages), for a mod from Modrinth, CurseForge, Hangar, SpigotMC or GitHub |
| needed by | Opens the mod that needs this one |

The other boxes depend on where the mod gets its file: `asset` for GitHub, `job` and `artifact` for Jenkins, `path`, `url` and `overwrite` for a file of your own. A file of your own also has **open in editor**, which uses `$EDITOR`, and `enter` on it under **from** previews it. A line with a mistake shows what's wrong, and Delete.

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

A `use folder "files"` row reads `./files/*`, because the things inside `files` are copied without the folder around them. Unfold the row with `enter` or `→` to see them. They aren't lines in `mcman.kdl`, so you can't move or delete them here.

## Comments

Deleting or moving a line takes the comment above it, if that line stands alone. A comment above several lines is a heading and stays put. So does a line you've commented out.

## Settings

`,` lists them. They're saved in `tui.toml`, next to mcman's [`config.toml`](../reference/config.md).

| Setting | Choices |
| --- | --- |
| icons | Original, Stroke, Emoji, Nerd Font, Plain (letters and words only) |
| images | on, off |
| versions | The version number, or what `mcman.kdl` says |
| sort | In file order, or by name (the file stays as it is) |
| add from | The source picked first in the [menu](#addons) |
| show changes before saving | on, off |
| mouse | on, off |

With Original or Stroke icons, each mod has its own icon after its name. Original draws each logo in its own colours and Stroke as a one-colour outline. Original is the default in kitty and other terminals that can draw them; everywhere else it's Emoji.
