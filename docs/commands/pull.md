# `mcman pull`

Brings changes you made in a built target's folder back into the project, such as a mod you added or a setting you changed while playing.

<<< @/examples/commands/pull.sh{sh}

<!--@include: @/generated/commands/pull.md-->

In a terminal it lists the changes and asks which to take. Anywhere else, without names or `--all`, it only lists them.

If you play through [`mcman edit`](./edit.md#playing-and-building), the same changes are listed there.

These are picked for you:

- a new mod, resource pack, shader or data pack. It becomes a Modrinth line when Modrinth knows the file, and is copied into the project when not
- another version of a mod you have, which updates its line
- a mod you deleted or renamed to `.jar.disabled`, whose line is removed, also from the modpacks you make
- your own file (`use file`, `use folder`) that changed, which is copied back

These are listed but not picked:

- removing something another `files`, `client` or `server` target uses too
- a file the project changed as well since the last build
- a file from an included pack, which gets a `use file` of its own
- new files elsewhere, such as the configs mods make, one line per folder
- your own file with `meta:overwrite=#false`, which players are meant to change

What `pull` can't change for you, such as a mod that comes from an included pack, is listed with what to do. Saves, logs, crash reports, screenshots and caches are never listed.

To take only some, name them as they are listed, or name a folder. `--all` takes everything except conflicts and removing what another `files`, `client` or `server` target uses.

`pull` works on `files`, `client` and `server` targets that have been built.
