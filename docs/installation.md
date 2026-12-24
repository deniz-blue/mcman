# Installation

No releases yet. Build it with [Rust](https://rustup.rs/):

```sh
git clone --branch cardboard https://github.com/deniz-blue/mcman
cd mcman
cargo install --locked --path crates/mcman-cli
```

`use git` needs `git`, `use buildtools` needs `java`.

## Shell completions

```sh
mcman completions fish > ~/.config/fish/completions/mcman.fish    # for fish
```

<!--@include: @/generated/commands/completions.md-->
