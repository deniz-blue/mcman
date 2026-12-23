# `mcman browse`

Search for mods and download them, without a pack. It searches Modrinth, CurseForge, Hangar and GitHub.

```sh
mcman browse                                        # the search page
mcman browse create                                 # with a search typed in
mcman browse modrinth/create                        # straight to a project's page
mcman browse https://github.com/EssentialsX/Essentials
mcman browse --version 1.21.1 --loader fabric sodium
```

| Option | Does |
| --- | --- |
| `--version` | Only what works with this Minecraft version |
| `--loader` | Only what works with this loader, such as fabric or paper |

Without them you see every version, and each one says which Minecraft versions and loaders it's for.

The sites are across the top, the search is under them and the results below. `↑` `↓` move between the three, `←` `→` choose the site, and typing goes into the search from anywhere. `enter` opens a result. You can paste an address into the search. CurseForge needs [a key](../reference/config.md#curseforge).

## Downloading

**Download** on a project's page saves its newest release into the folder you're in. For another version, go to the **Versions** tab and press `enter` on it. When a release has several files, you pick one.

A file that's already there is never replaced. Nothing else is written to the folder.

`esc` goes back to the search, and leaves from there. `q` leaves from a project's page.
