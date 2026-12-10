# Getting started

## Make a project

```sh
mcman init project my-server
cd my-server
```

This writes a starter `mcman.kdl`: a Paper server with LuckPerms.

```kdl
target smp

platform minecraft version="1.21.1"
platform paper

dir plugins {
	use modrinth luckperms
}
```

## Build it

```sh
mcman build
```

The target `smp` has no `path`, so `plugins/` appears next to `mcman.kdl`. To keep the output separate, give it one:

```kdl
target smp path="./server"
```

mcman does not download the server jar for you. Add it like any other file:

```kdl
use download "https://example.com/paper.jar" path="server.jar"
```

## Add things

Every [`use`](../reference/use.md) line adds something, and [`dir`](../reference/manifest.md#dir) says which folder it goes in. Here are two plugins from Modrinth and a folder of your own configs:

```kdl
target smp path="./server"

platform minecraft version="1.21.1"
platform paper

dir plugins {
	use modrinth luckperms
	use modrinth chunky
}

dir config {
	use folder "./config"
}
```

## Update

The first build writes `mcman.lock`, and later builds stick to the versions in it. To move to newer ones:

```sh
mcman update            # everything
mcman update chunky     # only this
mcman build
```

## What to commit

`mcman.kdl`, `mcman.lock` and your own files. `init` already added `.mcman.state.json` to `.gitignore`.
