# Build and update

<<< @/examples/commands/build.sh{sh}

## `mcman build` {#build}

<!--@include: @/generated/commands/build.md-->

With `--locked`, a build that would change `mcman.lock` fails and lists every difference.

## `mcman update` {#update}

<!--@include: @/generated/commands/update.md-->

## `mcman explain` {#explain}

<!--@include: @/generated/commands/explain.md-->

## Files you changed

A file you changed by hand is left alone (`Kept`). Removing a line from `mcman.kdl` deletes its files, unless you changed them.

## Broken entries

An entry that can't be fetched only stops the targets that use it, and a target that can't be exported or installed only stops itself. The rest are built and updated, and every error is listed at the end. The broken entry keeps its old version in `mcman.lock`.
