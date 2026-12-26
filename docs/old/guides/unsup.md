# Give players updates with unsup

<<< @/examples/target/unsup.kdl{kdl}

1. `mcman build`, then put the `pack` folder on a web server.
2. Each player adds `unsup.jar` as a Java agent (mcman doesn't include it), with this `unsup.ini` in the game folder:

```ini
version=1
preset=minecraft
source_format=unsup
source=https://example.com/pack/manifest.json
```

To send out a change, build and upload again.

Keep `pack/` and `.mcman.state.json` between builds, or people who already have the pack stop getting updates.
