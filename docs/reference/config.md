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
| `github_token` | `GITHUB_TOKEN` | more [GitHub](/reference/use/github) requests an hour, publishing releases |
| `modrinth_token` | `MODRINTH_TOKEN` | [publishing](/reference/commands/publish) to Modrinth |
| `curseforge_upload_token` | `CURSEFORGE_UPLOAD_TOKEN` | publishing to CurseForge |
| `ftp_password` | `FTP_PASSWORD` | publishing over FTP |
| `store` | `MCMAN_STORE` | where downloads go (`~/.cache/mcman` on Linux) |

The environment variable wins over the file, `--store` over both. `mcman store clear` deletes the downloads.
