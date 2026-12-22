# Settings and keys

Settings that belong to your machine go in mcman's `config.toml`, never in `mcman.kdl` or the project:

| OS | Where |
| --- | --- |
| Linux | `~/.config/mcman/config.toml` |
| macOS | `~/Library/Application Support/mcman/config.toml` |
| Windows | `%APPDATA%\mcman\config.toml` |

```toml
store = "/mnt/big-disk/mcman"
curseforge_api_key = '…'
```

| Setting | Environment variable | What it's for |
| --- | --- | --- |
| `curseforge_api_key` | `CURSEFORGE_API_KEY` | [CurseForge](#curseforge) mods |
| `github_token` | `GITHUB_TOKEN` | More [GitHub](./use.md#github) lookups an hour |
| `store` | `MCMAN_STORE` | Where the [store](../concepts/lockfile.md#the-store) goes |

An environment variable wins over the file. `--store` wins over both.

## CurseForge

A packwiz pack can list mods that are downloaded from CurseForge. To [include or import](../commands/import.md) one, or to [`use curseforge`](./use.md#curseforge), mcman needs an API key from the [CurseForge console](https://console.curseforge.com/).

Set it in the environment, which is what you'd do in CI. Keep the single quotes, so the shell leaves any `$` in the key alone:

```sh
export CURSEFORGE_API_KEY='…'
```

Or save it in `config.toml`:

```toml
curseforge_api_key = '…'
```

The key is only needed while mcman looks a mod up. Once it's in `mcman.lock`, builds work without it.

Some authors don't allow their mods to be downloaded outside CurseForge. mcman can't fetch those.
