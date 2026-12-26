# Settings and keys

| OS | `config.toml` |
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
| `curseforge_api_key` | `CURSEFORGE_API_KEY` | [CurseForge](/guide/going-further/curseforge) mods |
| `github_token` | `GITHUB_TOKEN` | more [GitHub](/reference/use/github) requests an hour |
| `store` | `MCMAN_STORE` | where downloads go (`~/.cache/mcman` on Linux) |

The environment variable wins over the file, `--store` over both. `mcman store clear` deletes the downloads.
