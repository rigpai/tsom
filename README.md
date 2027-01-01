# tsom

A writing tool for prose that cites a [yidam](https://github.com/goedelsoup/yidam) corpus, with checked citations, change
tracking and refactoring. A **corpus** is a Git repository of linked notes, kept with yidam. A **manuscript** is prose that
rests on one.

> **Design stage.** Nothing works yet. The app opens a window that shows the engine's version, and the `tsom` command
> only reports its version.

The design is [RFC-0001](docs/rfcs/0001-a-manuscript-cites-the-corpus-by-span.md). Read it first. In short:

- **A sentence carries an anchor.** An anchor names a node of the corpus and quotes the node's exact words.
- **tsom compiles each anchored sentence** into the record that `yidam derive check` reads.
- **yidam gives the verdict.** tsom computes none of its own.
- **A model suggests a passage, and the writer accepts it.**
- **The writer never needs git or Markdown.** The file on disk stays Markdown.

## What is here

| Folder | What it holds |
| --- | --- |
| [`crates/tsom-core`](crates/tsom-core) | The engine, a Rust library |
| [`crates/tsom`](crates/tsom) | The `tsom` command, which runs the engine without a window |
| [`app`](app) | The desktop app: a React page in a [Tauri](https://tauri.app) window, with the engine built in |
| [`docs/rfcs`](docs/rfcs) | The design, and [how a design changes](docs/rfcs/README.md) |

The `tsom` command has three subcommands: `check`, `init` and `adopt`. Each one says that it is not built yet, and exits
with code 2, which means that it could not run.

## Work on it

You need [mise](https://mise.jdx.dev) and [rustup](https://rustup.rs). The app is built for macOS first, which needs the
Xcode command line tools. For Linux, install [the libraries Tauri lists](https://tauri.app/start/prerequisites/).

```sh
mise trust && mise install
mise run check   # everything CI runs
mise run dev     # start the app
```

| Command | What it does |
| --- | --- |
| `mise run check` | Runs the three tasks below |
| `mise run check:engine` | Checks the Rust formatting, then lints and tests the engine and the `tsom` command |
| `mise run check:app` | Typechecks, lints and builds the app's page, then lints the app's Rust side |
| `mise run check:deny` | Checks every Rust dependency for advisories, licenses and sources |
| `mise run dev` | Starts the app, and reloads it when a file changes |

`cargo fmt --all` formats the Rust code. In `app/`, `npm run format` formats the page. `cargo run -p tsom -- --version`
runs the command.

**To change a tool's version:**

- **Rust:** change `channel` in `rust-toolchain.toml` and `rust-version` in `Cargo.toml` together.
- **Node or cargo-deny:** change `mise.toml`, then run `mise lock --platform linux-x64,linux-arm64,macos-arm64`. When
  Node moves to a new major version, move `@types/node` in `app/package.json` to the same one. Dependabot leaves that
  to you.
- **A package:** versions in `app/package.json` are exact. Dependabot opens a pull request for each update.

## Unfinished

**Choices the owner has not confirmed.** Each stands only until the owner decides.

- **The app's identifier** is `ai.rigp.tsom`, in `app/src-tauri/tauri.conf.json`. The system keys the app's saved data
  to it.
- **The icon.** [`app/src-tauri/icons/icon.png`](app/src-tauri/icons/icon.png) is a plain grey square, because Tauri
  needs a file there to compile.
- **MPL-2.0 is allowed for five named crates** in [`deny.toml`](deny.toml): `cssparser`, `cssparser-macros`,
  `dtoa-short`, `option-ext` and `selectors`. Tauri brings them in.
- **Only the owner moves an RFC to `Accepted` or `Rejected`**, in [`docs/rfcs/README.md`](docs/rfcs/README.md).

Settle the identifier and the icon before any release.

**Work that is left**

- **Everything in the RFC's build order.** The first step is the engine, with `init`, `check` and `adopt`.
- **The design.** The page uses a small plain stylesheet, [`app/src/app.css`](app/src/app.css). A tsom layer in
  [`rigpai/design`](https://github.com/rigpai/design) comes later, and the page then uses its bundle.
- **The ruleset** that requires the `Engine`, `App`, `App (macOS)` and `Supply chain` checks, in
  `rigpai/infrastructure`.
- **An installer.** `bundle.active` is `false` in `tauri.conf.json`. Signing and updates are not set up.
- **Nothing is published.** Each crate has `publish = false`, and no name is reserved anywhere.

## License

[MIT](LICENSE).
