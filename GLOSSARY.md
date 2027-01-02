# Glossary

What the words in this code mean. For anyone changing it, agents included.

Before adding a type, look here first. If the thing already has a name, use that type. If it's new, add it here in the same commit. A new type holding a source, a side and a version is an `Addon` again, and one holding a url, a hash and a size is a `File` again.

## Addons

- **Addon**: something a pack wants installed: an `AddonSource` and an `AddonMeta`. There is one `Addon` type. Nothing else holds a source with its own copy of the side, name or version.
- **AddonSource**: where an addon comes from (`modrinth`, `github`, `download`, `file`, …) and which version. It doesn't know its folder or its side.
- **AddonMeta**: everything about an addon that doesn't change which files it is: side, name, optional, overwrite. Written as `meta:`. Changing it never looks anything up again.
- **Written source**: an `AddonSource` as it is in the pack. It may leave the version out, or say `latest`.
- **Resolved source**: an `AddonSource` with nothing missing, so it always means the same files. Files and folders on this computer never get one, they are read as they are. The same type as a written one. The lockfile says which resolved source a written one became. Looked-up data that stays true (version number, file, project title) is keyed by it.
- **Kind**: two different things.
  - `AddonKind`: which source type it is, such as `modrinth` or `git`.
  - `ProjectKind`: what it is in the game: mod, plugin, resource pack, shader or data pack.
- **Project**: the page on Modrinth, CurseForge or Hangar. It has many versions, and a version has one or more files.
- **Version id** and **version number**: the id is the site's own and belongs to exactly one version. The number is what the author typed (`0.6.13`), and several versions of a project can share it.
- **Channel**: release, beta or alpha.

## The manifest

- **Manifest**: `mcman.kdl`. Other formats have a manifest of their own; say whose when it isn't ours.
- **use**: the line that adds an addon.
- **include**: the line that takes in another modpack. It names a source, like `use` does.
- **exclude**: leaves something out of an included pack.
- **dir**: a folder in the output. It only says where files go. A folder never decides the loader or the kind of what's in it.
- **package**: inputs, build steps, and a selection of what comes out.
- **group**: a boundary. A target gets what is in its own group and in the groups around it.
- **target**: one output: a path and a type (`server`, `client`, `files`, `packwiz`, `mrpack`, …).
- **Platform**: what the pack runs on, with a version: Minecraft itself, a loader or server software.
- **Loader**: Modrinth's word for what a version was made for (`fabric`, `paper`, …).
- **Side**: client, server or both.

## From manifest to files

- **Flatten**: work out what each target gets, without the groups.
- **Resolve**: turn a written source into exact files. This is the step that asks the network.
- **Lockfile**: `mcman.lock`. The answers from resolving, so the next build doesn't ask again. It only makes things faster: without it, everything is looked up again.
- **File** (`lockfile::File`): one file with its path, url, checksums and size. Use it wherever a file to download is meant.
- **Store**: the folder on this computer with everything downloaded or built before, by checksum.
- **Build**: write the targets. Also the `build` steps in a package.

## The editor

- **Pack**: whatever is open, in any format. `PackDocument` is what every format can do.
- **Tree**: what the pack says, and nothing else. Titles, resolved versions and updates are looked up and kept next to it.
- **Edit**: one change to a pack. Each format applies it or refuses it.
- **Pin**: write an exact version. **Unpin**: take it out again. **Update**: move to a newer version and keep it written the way it was.

## Words with two meanings

- **Entry**: `mcman_edit::Entry` is a row in the tree. `lockfile::Entry` is one answer in the lockfile.
- **Version**: of an addon, a platform, or the lockfile format. Say which.
- **Metafile**: packwiz's `.pw.toml`. Not `AddonMeta`.
- **Source**: `AddonSource`, unless it's an error's cause.
