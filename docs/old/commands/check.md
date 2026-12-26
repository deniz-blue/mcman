# `mcman check`

Finds what would crash or be missing before you start the game. It reads the mods and plugins themselves, so it works wherever they came from.

<<< @/examples/commands/check.sh{sh}

<!--@include: @/generated/commands/check.md-->

Like `build`, it first adds anything new to `mcman.lock` and downloads what is missing.

An error means the game or server will not start properly. `check` then exits with 1.

- a mod or plugin needs another one that is not there, or another version of it
- two mods that say they do not work together
- a mod needs another Minecraft or loader version
- the same mod twice on Quilt, Paper or Velocity

A warning means it still runs.

- the same mod twice on Fabric, NeoForge or Forge, where only one of them loads
- a mod made for another loader, which is left out by the game
- a client only mod in a server target, or the other way around
- a mod that says it may have problems with another
- a file that could not be read

Recommended and suggested mods are not reported. Sponge plugins are not checked.
