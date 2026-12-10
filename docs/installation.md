# Installation

mcman has no releases yet. Build it from source with [Rust](https://rustup.rs/):

```sh
git clone --branch cardboard https://github.com/deniz-blue/mcman
cd mcman
cargo install --locked --path crates/mcman-cli
```

That puts `mcman` in `~/.cargo/bin`.

Two kinds of entry run other programs: [`use git`](./reference/package.md) needs `git`, and [`use spigot`](./reference/use.md#spigot) needs `java`.

## Shell completions

`mcman completions <shell>` prints a script for `bash`, `elvish`, `fish`, `powershell` or `zsh`:

```sh
mcman completions fish > ~/.config/fish/completions/mcman.fish
```
