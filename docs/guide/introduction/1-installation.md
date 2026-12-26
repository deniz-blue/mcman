# Installation & Setup

There's a few ways to install `mcman` depending on your OS or environment.

## Installation

The only requirement for `mcman` is to have `git` installed, but it is optional unless you want to `use git` in your project.

### Linux / macOS

### Windows

### Build from source

```bash
cargo install https://github.com/deniz-blue/mcman.git
```

## Setup

No extra setup is required to use `mcman`. These steps are optional.

### Shell Completions

To get shell completions, run the following command:

```bash
mcman completions <shell>
```

### Editor Support

`mcman`'s main config file is written in [KDL](https://kdl.dev/). `mcman` comes with a [Language Server](https://microsoft.github.io/language-server-protocol/) that provides editor support for `mcman.kdl` files. You can start the language server by running the following command:

```bash
mcman lsp
```

We also have a [VSCode extension](../../../editors/vscode)!
