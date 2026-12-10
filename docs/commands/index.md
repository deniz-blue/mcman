# CLI Commands

This section shows the commands of mcman. You can type `mcman`, `mcman help` or `mcman --help` for a basic list of it.

## Cheatsheet

- Create
    - `mcman init`: create new server
    - `mcman init project --from <pack>`: start from an mrpack, packwiz or packweave pack ([Import](./import.md))
- Build
    - `mcman build`: build the server
    - `mcman run`: build then run the server
    - `mcman run --test`: build then run to test if it works
    - `mcman dev`: start a dev session
- Export/Import
    - `mcman build <target>`: write a pack target ([Export](./export.md))
    - `include mrpack|packwiz|packweave "<pack>"` in `mcman.kdl`: build on top of a pack ([Import](./import.md))
- Info
    - `mcman info`: show info about the server
    - `mcman version`: show version
- Cache
    - `mcman cache path`: print cache path
    - `mcman cache open`: open the cache folder
    - `mcman cache list [-d]`: list caches, `-d` for detailed
    - `mcman cache clear`: delete caches without confirm
- Misc
    - `mcman markdown`: render markdown templates
    - `mcman download <dl>`: download a downloadable
    - `mcman world unpack [world]`: unzip a world
    - `mcman pull <file>`: pull files from `server/` to `config/`
    - `mcman env gitignore`: edit git dotfiles
    - `mcman env docker`: create default docker files
