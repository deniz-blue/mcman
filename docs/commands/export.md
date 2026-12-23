# Make a modpack

```kdl
platform minecraft version="1.21.1"
platform fabric loader="0.16.10"

meta name="My Pack" version="1.0.0"

dir mods {
    use modrinth sodium
    use modrinth modmenu meta:side=client
}

target mrpack path="./out/mrpack" type=mrpack
target packwiz path="./out/packwiz" type=packwiz
target packweave path="./out/packweave" type=packweave
```

```sh
mcman build            # all three
mcman build packwiz    # only one
```

[mrpack](/reference/target/mrpack), [packwiz](/reference/target/packwiz), [packweave](/reference/target/packweave), [unsup](/reference/target/unsup)
