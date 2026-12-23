# Getting started

<<< @/examples/commands/start.sh{sh}

Add the server jar to the new `mcman.kdl`:

```kdl
use papermc paper    // server jar
```

```sh
mcman build
```

## Add things

```kdl
target smp path="./server"    // its own folder

platform minecraft version="1.21.1"
platform paper

use papermc paper             // server jar

dir plugins {
    use modrinth luckperms
    use modrinth chunky
}

dir config {
    use folder "./config"     // your configs
}
```

## Newer versions

```sh
mcman update           # everything
mcman update chunky    # only Chunky
mcman build            # then build
```

Commit `mcman.lock` too, so everyone gets the same versions.
