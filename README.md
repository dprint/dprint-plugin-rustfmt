# dprint-plugin-rustfmt

[![npm version](https://img.shields.io/npm/v/@dprint/rustfmt.svg)](https://www.npmjs.com/package/@dprint/rustfmt) [![CI](https://github.com/dprint/dprint-plugin-rustfmt/workflows/CI/badge.svg)](https://github.com/dprint/dprint-plugin-rustfmt/actions?query=workflow%3ACI)

Adapter for [rustfmt](https://github.com/rust-lang/rustfmt) for use as a formatting plugin in [dprint](https://github.com/dprint/dprint). It formats Rust files (`.rs`).

## Install

[Install](https://dprint.dev/install/) and [setup](https://dprint.dev/setup/) dprint.

Then in your project's directory with a dprint.json file, run:

```shellsession
dprint add rustfmt
```

Note: You do not need rustfmt or Rust installed as dprint will run rustfmt from the .wasm file in a sandboxed environment.

## Configuration

To add configuration, specify a `"rustfmt"` key in your dprint.json. The options are rustfmt's [configuration options](https://rust-lang.github.io/rustfmt/), with the same names and values as a `rustfmt.toml` file:

```jsonc
{
  "rustfmt": {
    "edition": "2021",
    "max_width": 120,
    "imports_granularity": "Module",
    "group_imports": "StdExternalCrate",
  },
  "plugins": [
    // ...etc...
  ],
}
```

- The plugin doesn't read `rustfmt.toml` files.
- `edition` defaults to `"2024"`, since the plugin can't read it from `Cargo.toml` like `cargo fmt` does. rustfmt's own default is `"2015"`. Set it to your crate's edition, and the style edition follows it like with rustfmt.
- dprint's `lineWidth`, `indentWidth`, `useTabs` and `newLineKind` set rustfmt's `max_width`, `tab_spaces`, `hard_tabs` and `newline_style`.
- Unstable options (ex. `imports_granularity`) work without a nightly toolchain, like rustfmt's `--config` flag.
- Options for rustfmt's command line, like `ignore` and `emit_mode`, aren't supported. Use dprint's `"excludes"` instead of `ignore`.
- Range formatting (ex. format selection in an editor) formats the statements and items the range touches, through rustfmt's `file_lines`.

For an overview of the config, see https://dprint.dev/plugins/rustfmt/config/

## JS Formatting API

- [JS Formatter](https://github.com/dprint/js-formatter) - Browser/Deno and Node
- [npm package](https://www.npmjs.com/package/@dprint/rustfmt)

## Versioning

This repo automatically upgrades to the rustfmt of the latest stable Rust release once a day. You can check which one is being used by looking at the `channel` in the rust-toolchain.toml file in this repo:

https://github.com/dprint/dprint-plugin-rustfmt/blob/main/rust-toolchain.toml

At the moment, the version of this plugin does not reflect the version of rustfmt.

## How it works

rustfmt uses the Rust compiler's parser crates (`rustc_ast`, `rustc_parse`, and others), which only ship as part of the compiler for native targets. To build rustfmt for Wasm, [scripts/update.ts](scripts/update.ts) copies rustfmt and the compiler crates it needs from the Rust release's source into `vendor/rust`, applies the small changes in [patches](patches), and they're built from source with that same Rust release.

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details. rustfmt and the Rust compiler crates in `vendor/rust` are licensed under the MIT License or the Apache License 2.0 - see [vendor/rust/COPYRIGHT](vendor/rust/COPYRIGHT).
