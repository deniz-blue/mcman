# `mcman edit`

Opens a pack in the terminal. It takes `mcman.kdl`, a packwiz `pack.toml`, or a folder holding one. `mcman` alone does the same in such a folder.

```sh
mcman edit
mcman edit ~/packs/neko/pack.toml
```

| Key | Does |
| --- | --- |
| `a` | Add from Modrinth: at the cursor inside `mods`, `resourcepacks` or `shaderpacks`, elsewhere into the pack's own |
| `u` | Update |
| `d` | Remove |
| `m` | Pick up, then put down with `m` or `enter` |
| `s` | Side, of the marked entries if there are any |
| `space` | Mark several |
| `enter` | Details |
| `/` | Filter |
| `ctrl+z` | Undo |
| `w` | Save, after showing what changes |
| `?` | All keys |

Nothing is written before `w`. Files changed on disk since they were opened keep those changes, and yours go on top; a change to the same lines is refused. In `mcman.kdl`, an added mod gets `meta:side` when Modrinth's side differs from the one its `dir` passes down. Updating an entry that pins a `version=` changes the pin; for the others only `mcman.lock` changes. In a packwiz pack the metafile, `index.toml` and `pack.toml` change.
