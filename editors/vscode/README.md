# mcman for VS Code

Errors, completion, hover, version hints, quick fixes and links for `mcman.kdl`, from `mcman lsp`.

It needs an `mcman` with the `lsp` command, on `PATH` or named in the `mcman.path` setting.

A file named `mcman.kdl` opens as mcman even if your settings give `*.kdl` another language.

```sh
pnpm install
pnpm package
code --install-extension mcman-0.6.0.vsix
```

The KDL grammar and language configuration in `syntaxes/` come from
[kdl-org/vscode-kdl](https://github.com/kdl-org/vscode-kdl), under Apache-2.0
(`syntaxes/LICENSE`, `syntaxes/NOTICE`).
