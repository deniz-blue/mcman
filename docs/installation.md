[latest-win]: https://github.com/ParadigmMC/mcman/releases/latest/download/mcman.exe
[latest-linux]: https://github.com/ParadigmMC/mcman/releases/latest/download/mcman

# Installation

Here are a few ways to install mcman. [Whats Next? ->](./concepts/getting-started.md)

## Github Releases

You can use the links below to get the mcman executable.

[Windows][latest-win] [OSX/Linux][latest-linux]

[Github Releases Page](https://github.com/ParadigmMC/mcman/releases) [Build Action (nightly)](https://github.com/ParadigmMC/mcman/actions/workflows/build.yml)

## Windows: Scoop

Add the [minecraft](https://github.com/The-Simples/scoop-minecraft) bucket and install mcman:

```powershell
scoop bucket add minecraft https://github.com/The-Simples/scoop-minecraft
scoop install mcman
```

[Scoop](https://scoop.sh/) is a command-line installer for Windows. You can use 2 commands in powershell to install it. (4 commands in total to install mcman!)

## AUR: mcman-bin

`mcman` is [available](https://aur.archlinux.org/packages/mcman-bin) in AUR as `mcman-bin`

```sh
https://aur.archlinux.org/mcman-bin.git
```

## Linux: curl

Install to `/usr/bin` using `curl`:

```sh
sudo curl -L -o /usr/bin/mcman https://github.com/ParadigmMC/mcman/releases/latest/download/mcman
sudo chmod +x /usr/bin/mcman
```

## Cargo/Rust

If you have rust installed, you can compile mcman from source:

```sh
cargo install --git https://github.com/ParadigmMC/mcman.git
```
