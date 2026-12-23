# A server and a pack from one file

<<< @/examples/target.kdl{kdl}

## One side only

```kdl
dir mods {
    use modrinth lithium                     // both sides
    use modrinth modmenu meta:side=client    // client only
}
```

## Different mods per target

<<< @/examples/group.kdl{kdl}
