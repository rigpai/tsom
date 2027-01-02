# tsom

A writing tool for prose that cites a [yidam](https://github.com/goedelsoup/yidam) corpus, with checked citations, change
tracking and refactoring. A **corpus** is a Git repository of linked notes, kept with yidam. A **manuscript** is prose that
rests on one.

> **Early stage.** `tsom init`, `tsom check` and `tsom adopt` work for Markdown and YAML files. The app shows a
> manuscript beside its sources, edits its text, and cites a sentence. With your key and your consent, a model suggests
> a passage of the corpus for it, and says where a sentence goes further than what it cites.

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

## Desktop design

The app uses [tsom v0.11.0 from rigpai/design](https://github.com/rigpai/design/releases/tag/v0.11.0).
The [vendored bundle](vendor/tsom) supplies the layout, fonts, theme and Folio artwork.
The page loads its assets locally. The welcome screen includes a guide to starting a manuscript.
Expand the Markdown footnote to see the citation example below. Opening a folder replaces the guide
with your manuscript, the list of documents and the evidence panel.

To update, verify the tsom archive against the release’s `SHA256SUMS`. Replace `vendor/tsom` with the
extracted directory. For Tauri, save the app icon with an opaque alpha channel. Run these from the root:

```sh
magick vendor/tsom/design/assets/app-icon-512.png -strip PNG32:app/src-tauri/icons/icon.png
mise run check:app
```

## Check a manuscript

You need a corpus and its yidam. Run these in the corpus's repository:

```sh
tsom init platform   # once: makes the folder `platform` a work
tsom check
```

An anchor names a node and quotes its exact words. Put it in a footnote when the sentence is your own, or above a
blockquote when the reader should see the node's words:

```markdown
The legislature sets the framework.[^framework]

[^framework]: cite: actor/ohio-general-assembly [inference]
    > It is the actor that sets the property tax framework

<!-- cite: actor/ohio-general-assembly [inference] -->
> It is the actor that sets the property tax framework
```

A node can declare a refusal: a sentence that says what the node does not establish. When you cite the paragraph that
holds it, yidam asks for an answer. Copy the refusal exactly, and say below it why your sentence survives:

```markdown
[^loss]: cite: period/depopulation [verified]
    > Eleven of the county's thirteen civil subdivisions lost population between 2020 and 2024.

    refusal:
    > It does not establish that the decline has ended.

    answer: The sentence reports the loss, and says nothing of its trend.
```

Above a blockquote there is no answer. Let the quote run on to take in the whole refusal, or use a footnote.

A YAML file states its claims first, and so can the frontmatter of a Markdown file. It holds one `claim`, or a list of
`claims` that each have a `text`:

```yaml
claim: The legislature sets the framework.
cites:
  - node: actor/ohio-general-assembly
    tag: inference
    span: It is the actor that sets the property tax framework
```

`tsom init` adds `tsom.toml`, and the lines that `.yidam/config.toml` lacks. `tsom check` prints one line for each
finding, with its file and line.

| Exit code | What it means |
| --- | --- |
| `0` | Every claim passed, and every required part is there |
| `1` | A claim failed, or a required part is missing or empty |
| `2` | The check could not run, so there is no verdict |

- **yidam gives the verdict.** tsom looks for it in `.yidam/bin`, then `YIDAM_BIN`, then `PATH`, then the mise shims.
- **Set a reach in `tsom.toml`.** With no destination, a claim of any standing passes.
- **A destination can require keys and sections.** A file that states a claim fails when one is missing or empty:

  ```toml
  [destination.feed]
  reach = "attributed"
  works = ["ledger"]      # without this line, every work goes there
  requires = ["limits"]   # a key in YAML or in frontmatter, or the words of a heading
  ```

- **tsom never passes over an anchor in silence.** If a file holds a form that is not built yet, such as a quotation
  of a source, the check stops with exit code 2 and names the line.

### Move from an older form

`tsom adopt` renames the older keys in the files that `tsom.toml` names: `rests_on` to `cites`, `quote` to `span`, and
`assertion` to `claim`. It changes nothing else in a file. Run it with `--dry-run` first, which writes nothing.

- **Commit your work first**, so that you can see and undo what it changed.
- **Change your own code too.** If a script or a test reads the older keys, it fails after the change.
- **A quote may fail after that.** yidam wants the node's exact words, with their bold and links.

## Read and edit a manuscript in the app

Start the app with `mise run dev`, then open the folder of a corpus whose `tsom.toml` names a work.

- **Choose an underlined sentence or quote.** The panel beside it shows the quoted words, the node's paragraph around
  them, and the sources that the node names. A quote in the flow is a claim of its own.
- **On narrow screens**, use Previous and Next to stay in Evidence. Choose “Back to sentence” to return to the
  selected words in the manuscript.
- **The panel shows yidam's verdict:** the tier of the claim, the standing of each anchor, every finding, and whether
  the claim is strong enough for each destination.
- **`!` marks a claim that the check failed.** The list of documents counts them.
- **The check runs when you open a folder**, after each save, and when you choose "Check again". Do that after you change
  a file in another program.

Type in the page to edit it. The toolbar sets the style of a paragraph, and has bold, italic, strikethrough and code.

- **Nothing is written until you save**, with the Save button, Cmd-S or Ctrl-S. Then only the lines that you edited
  change. Git is the only history, so commit your work first.
- **You can move or delete an anchor, a footnote, a table or a list, and not edit it.** Click it to choose it. Change its
  words in another program for now.
- **After you save without a table or a list, an undo cannot bring it back.** Git can. An anchor comes back, and so does
  a footnote that holds only anchors and answers.
- **The app says why when it cannot save.** Your words stay on the page. If another program changed the file, copy what
  you wrote before you open the file again.
- **The app asks before it drops words that are not saved.** On macOS it cannot ask when you quit from the Dock, log out
  or shut down.
- **A YAML file is shown, and not edited.**

### Cite a sentence

1. Put the cursor in the sentence and choose Cite. The panel searches the corpus for the words of the sentence. Change
   the words and choose Search to look for something else.
2. Choose a node, then the sentence of it that you want to quote. Choose a second one to take those between them too. To
   quote fewer words, select them in the field and choose "Keep only what is selected".
3. Choose "Cite in a footnote", or "Quote in the text" to show the node's words to your reader.
4. If the node refuses something there, write your answer. Only a footnote can hold one.
5. Save. yidam then checks the new anchor, and the panel shows its verdict.

- **yidam finds the nodes.** With no index it compares words and not meanings, and the panel says so.
- **The quoted words are always the node's own.** You can take fewer of them, and not change them.
- **The app writes no tag.** yidam gives the standing.
- **You can answer later.** When yidam asks for an answer, the panel has a place for it. You can also change one there.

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
| `mise run check:app` | Verifies the design files, then typechecks, lints, tests and builds the app's page, then lints the app's Rust side |
| `mise run check:deny` | Checks every Rust dependency for advisories, licenses and sources |
| `mise run dev` | Starts the app, and reloads it when a file changes |
| `mise run record` | Records again what yidam and the engine say of `app/example` |
| `mise run measure` | Measures whether a model finds the words that support a sentence. Only its `ask` asks a model and costs money |

`cargo fmt --all` formats the Rust code. In `app/`, `npm run format` formats the page. `cargo run -p tsom -- --version`
runs the command.

**To see the page in a browser**, run `npm run dev` in `app/`. There is no engine in a browser, so the page shows the
invented project in [`app/example`](app/example), as the engine recorded it. The page's tests read the same recording.
There, a save works only for the edits in [`app/example/edits.json`](app/example/edits.json), which the tests make, and
a search only for the words in [`app/example/searches.json`](app/example/searches.json). In **Cite**, search for
`river` to see the matching words. Open **The lower river**, then choose **Back to the results** to return to
that result. Search for `zebra` to see why no node matched.

When you change the example, one of those files or an answer of the engine, record it again with a real yidam:

```sh
TSOM_RECORD_WITH=/path/to/yidam mise run record
```

No model is asked in a browser. Its suggestions stand in [`app/example/suggestions.json`](app/example/suggestions.json),
which a person writes. Its opinions on the wording stand in
[`app/example/warnings.json`](app/example/warnings.json). They are written for the example, and a person reads them.

**To change a tool's version:**

- **Rust:** change `channel` in `rust-toolchain.toml` and `rust-version` in `Cargo.toml` together.
- **Node or cargo-deny:** change `mise.toml`, then run `mise lock --platform linux-x64,linux-arm64,macos-arm64`. When
  Node moves to a new major version, move `@types/node` in `app/package.json` to the same one. Dependabot leaves that
  to you.
- **A package:** versions in `app/package.json` are exact. Dependabot opens a pull request for each update.

## Unfinished

**Choices the owner has not confirmed.** Each stands only until the owner decides.

- **The app's identifier** is `ai.rigp.tsom`, in `app/src-tauri/tauri.conf.json`. The system keys the app's saved data
  to it, and tsom keeps the writer's key for the model under it. A new name loses both.
- **The icon.** [`app/src-tauri/icons/icon.png`](app/src-tauri/icons/icon.png) uses the light Folio app icon.
- **MPL-2.0 is allowed for five named crates** in [`deny.toml`](deny.toml): `cssparser`, `cssparser-macros`,
  `dtoa-short`, `option-ext` and `selectors`. Tauri brings them in.
- **Only the owner moves an RFC to `Accepted` or `Rejected`**, in [`docs/rfcs/README.md`](docs/rfcs/README.md).

Settle the identifier and the icon before any release.

**Work that is left**

- **The rest of the RFC's build order.** Step 1 still needs tsom to fetch a yidam
  when it finds none.
- **The ruleset** that requires the `Engine`, `App`, `App (macOS)` and `Supply chain` checks, in
  `rigpai/infrastructure`.
- **An installer.** `bundle.active` is `false` in `tauri.conf.json`. Signing and updates are not set up.
- **Nothing is published.** Each crate has `publish = false`, and no name is reserved anywhere.

## License

[MIT](LICENSE).
