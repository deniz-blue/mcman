# `package`

A `package` makes files out of other things, optionally by running commands. Use one to build a plugin from source:

```kdl
dir plugins {
	package my-plugin {
		use git "https://github.com/example/my-plugin" rev="main"
		build {
			execute "./gradlew build"
		}
		select "build/libs/my-plugin.jar" "my-plugin.jar"
	}
}
```

- The `use` lines are the inputs. They're put together in an empty working folder. `path="sub"` on a `use git` puts the repository in a subfolder of it, and `rev` is a branch, tag or commit.
- Each `execute` in `build` runs one command there. There's no shell, so no pipes or `&&`. `cd="sub"` runs it in a subfolder.
- `select <from> [to]` says what to keep and what to call it. Without `to` it keeps the file name. A package with a `build` needs at least one.

Without a `build`, `select` picks files straight from the inputs:

```kdl
package datapack-extras {
	use git "https://github.com/example/datapacks"
	select "packs/extra.zip"
}
```

A package is built again when its block changes, when a `use file` or `use folder` inside it changes, or on `mcman update`.
