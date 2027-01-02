# RFC-0001 — A manuscript cites the corpus by span

- **Status:** Accepted
- **Relates to (yidam):** RFC-0034 (local citation), RFC-0045 (derivation check), RFC-0046 (quotation), RFC-0058
  (signal citations), RFC-0063 (span records), RFC-0099 (what 1.0 promises)
- **Downstream reference cases:** `allen-county-ohio-affordability-2026` (`platform/`, `ledger/`),
  `ohio-136th-assembly-hb-96` (`dossier/`), `matt-huffman` (`dossier/`), `allen-county-ohio` (`web/`)

## Summary

tsom is a desktop writing app for prose that rests on a [yidam](https://github.com/goedelsoup/yidam) corpus. It looks
and works like a word processor, and its writer never needs to know git. A sentence in a manuscript names the node it
rests on and quotes the node's exact words. tsom turns each such sentence into the record
that `yidam derive check` reads, so yidam gives the verdict. tsom then does what yidam does not: it keeps the anchors
attached while prose is moved and renamed, it reports which sentences a change in the corpus breaks, and it renders the
document with its sources.

tsom computes no verdict of its own. It writes, moves, compiles and renders. yidam checks. A model suggests, and a
person decides.

## Problem

**The same gate has been built five times.** Four corpora each anchor reader-facing prose to a verbatim span of a node,
and compute how strong the claim may be. They use five forms that do not agree:

| Where | Form |
| --- | --- |
| affordability `platform/*.md` | `<!-- cite: node [tag] -->` followed by a blockquote of the node's words |
| affordability `ledger/entries/*.yml` | `claims: [{text, cites: [{node, tag, span}]}]` |
| hb-96 `dossier/*.yml` | `rests_on: [{node, span}]` |
| matt-huffman `dossier/**/*.md` | `rests_on: [{node, quote}]` in frontmatter |
| allen-county-ohio | `support!("node", "span")` in Rust, shown by an `AssertionCard` |

**yidam has the gate and not the writing side.** `yidam derive check` resolves a node, finds a span, reads its standing,
holds it to a declared reach and requires declared refusals to be answered. It reads four keys of a file and never the
prose. Nothing ties a sentence to its citation. yidam has no order of sections, no page locator, no bibliographic data
and no rendering. Its own RFCs measured that no corpus had taken up the hand-typed `cites:` form.

**Refactoring stops at `.yidam/`.** `yidam rename` rewrites edges. It does not rewrite prose links, `cites:` entries or
anything in a manuscript.

**Prose goes stale in silence.** One public artifact ran twenty-six days behind its corpus. An audit of 1,365 statements
found three false or stale, one of them two hours after it was written.

**The commonest real fault is wording stronger than the source.** Two audits of 80 claims each found 7
overstated, and 3 that no listed source supports. No person ruled on them by hand, because finding the passage took
too long.

## Proposal

### 1. The manuscript lives beside the corpus

A manuscript is a set of Markdown and YAML files in the repository that holds the corpus, outside `.yidam/corpus/`. Its
folders are listed in `[object] paths` of `.yidam/config.toml`, so a commit that touches only prose is free of the
corpus's commit vocabulary. Three corpora reached this rule separately, and yidam's own walkthrough says the same.

A manuscript in another repository cites the corpus as a tonpa dependency. That is a later phase.

### 2. One anchor form, in two places

The writer sees rich text. This section is the file the app writes, which a person can also read and edit by hand.

An anchor is a cite line followed by a blockquote of the node's exact words.

**In the flow**, when the reader should see the corpus's words. This is the plank form, unchanged:

```markdown
<!-- cite: actor/ohio-general-assembly.yml [inference] -->
> It is the actor that sets the property tax framework — reduction factors, the homestead
> exemption, the assessment ratio
```

**In a footnote**, when the sentence makes the claim in the writer's own words:

```markdown
The legislature sets the framework, so the largest changes are not local ones.[^framework]

[^framework]: cite: actor/ohio-general-assembly [inference]
    > It is the actor that sets the property tax framework — reduction factors, the homestead
    > exemption, the assessment ratio
```

- The footnote marker ends the sentence it supports. That sentence is the claim. A marker inside a sentence supports the
  words before it.
- Markers side by side support one sentence, and all their anchors are its evidence. Two sentences may share a footnote.
  Each is a claim of its own.
- A cite line names a node as `<class>/<name>`. A trailing `.yml` is allowed and ignored, as in a yidam `cites:` entry.
  The app writes the name without it. The plank form with `.yml` stays valid and needs no change.
- The tag is optional. When written, yidam holds it to the standing the corpus gives the span.
- A footnote may hold more than one anchor, and other words beside them. Each cite line is a paragraph of its own, and
  the blockquote comes next. Everything after the footnote's first line is indented by four spaces, as GitHub asks.
- A footnote definition sits below its paragraph, so it moves with the paragraph.
- The file is valid Markdown. GitHub shows each footnote with the node's words, with no tool.
- The label is the manuscript's own name for the anchor. It never enters a yidam identifier. Any label that Markdown
  allows is allowed here.
- A cite line inside a code block is an example. tsom does not read it as an anchor. `platform/README.md` in the
  affordability corpus holds one.

**An anchor is never skipped in silence.** `tsom check` fails on each of these:

- a cite line that it cannot read, or that no blockquote follows
- a cite line in the prose that is neither a comment nor in a footnote
- a marker with no definition, whatever it was for
- an anchor's footnote with no marker, or with a label that an earlier footnote has
- a marker that no sentence stands before

**A footnote answers a refusal below the anchor that meets it.** A node can declare a refusal, which is a
sentence that says what the node does not establish. The words below are an example:

```markdown
Most of the county's subdivisions lost people.[^loss]

[^loss]: cite: period/depopulation [verified]
    > Eleven of the county's thirteen civil subdivisions lost population between 2020 and 2024.

    refusal:
    > It does not establish that the decline has ended.

    answer: The sentence reports the loss, and says nothing of its trend.
```

- `refusal:` is a paragraph of its own. The blockquote after it holds the refusal in the node's exact words, with their
  bold and links.
- `answer:` starts the next paragraph. The rest of that paragraph is the answer, in the writer's own words.
- So a blockquote always holds the corpus's words, and the writer's words are never in one.
- A refusal belongs to the node of the nearest cite line above it in the footnote. It names no node of its own.
- An anchor may have more than one refusal. Each has its own answer.
- An answer serves every sentence that the footnote supports. With markers side by side, it serves the whole claim.
- tsom writes each pair to the artifact's `answers`. yidam decides whether the refusal is declared, and whether it
  needed an answer.
- The answer is the writer's. The app copies the refusal from the node, and a person writes the answer. No model
  suggests one.
- GitHub shows the refusal and the answer to every reader of the footnote.

`tsom check` also fails on each of these:

- a `refusal:` with no cite line above it, with words after the colon, or with no blockquote next
- a refusal with no `answer:` next, or an answer with no words
- an `answer:` that follows no refusal
- a slip such as `Refusal:` or `Answers:`

A footnote with no cite line is a plain note, and its words may start with `refusal:` or `answer:`. Only a `refusal:`
that stands alone still fails there, because its cite line is missing.

**In the flow there is no answer.** A quoted block has no words of the writer's. Its quote can run on to take in the
whole refusal, and then yidam asks for no answer. If the quote cannot do that, the writer uses a footnote.

**Tried with yidam 0.39.0**, on a copy of a node that was given a refusal for the trial:

| In the artifact | yidam says |
| --- | --- |
| The refusal word for word, with any line breaks, and an answer | Passes |
| The refusal without its bold, in another case, or only a part of it | Unanswered, and a stale answer |
| An empty answer | Unanswered |
| The whole refusal quoted as a span, alone or inside a longer one, and no answer | Passes |
| An answer to a refusal in a paragraph that is not cited | A stale answer |

None of the reference corpora has a `refuses:` entry yet, so no real document can try the form.

**Anchors are declared and never inferred.** yidam measured guessed quotations at 26 right out of 237.

### 3. A sentence may cite a source directly

A sentence may rest on a catalog entry without passing through a node.

A bare reference, with an optional locator, uses Pandoc's form:

```markdown
The plan was adopted in March [@acfr-2025, p. 94].
```

A quotation uses the footnote form, with `source:` in place of `cite:`:

```markdown
The district owes $120.6 million within the year.[^due]

[^due]: source: acfr-2025, p. 94
    > $120,605,000 of it due within the year
```

- The key is the catalog entry's slug.
- The locator lives in the manuscript, because a yidam quotation has no locator field.
- tsom checks that the entry exists and was obtained, by reading yidam's reports.
- **Checking the quoted words against the source's bytes is yidam's work.** yidam has that predicate for quotation
  properties on nodes and for nothing else. tsom does not copy it. Section 9 lists the change this needs in yidam. Until
  it lands, tsom reports a direct quotation as unchecked, as yidam reports `quotation-unchecked`.

### 4. YAML claim documents are a second manuscript format

A YAML document states claims first. tsom reads yidam's own keys:

```yaml
# one claim
claim: Eleven of the county's thirteen civil subdivisions lost population between 2020 and 2024.
cites:
  - node: period/depopulation
    tag: verified
    span: >-
      Eleven of the county's thirteen civil subdivisions lost population between 2020 and 2024.
```

```yaml
# several claims, the ledger's shape
claims:
  - text: Fifty-four out of fifty-four.
    cites:
      - node: measure/denial-rate-above-appraised-value-lima-2018-2025
        span: >-
          Denial Rate on Home-Improvement Applications Asking More Than the House Is Worth
```

- A file whose name ends in `.yml` or `.yaml` is a YAML document. It holds one claim, or a list of them, and not both.
- `tag` is optional. A trailing `.yml` in `node` is allowed and ignored, as in Markdown.
- A claim that rests on nothing says so: `cites: []`. yidam counts it as open.
- `answers` stands beside `cites`. Each entry has yidam's three keys: `node`, `refusal` and `answer`.
- A document may set `reach`, which is yidam's key too. tsom uses the stricter of that reach and the destinations'.
- Every other key belongs to the repository: `figure`, `limits`, `not_asserted`, `examined_not_used`, `actor`. A
  destination may require one of them (section 7).

**A claim is never skipped in silence, as in section 2.** `tsom check` fails on each of these:

- a file that does not read as one YAML document, or that states no claim
- a claim with no words, or with no `cites`
- a citation with no `node` or no `span`
- an answer that lacks one of its three keys
- a key of yidam's whose value is not of the right kind, or that stands outside the list of claims

tsom reads YAML with the library that yidam uses, and with the same settings for words, so both read the same words.
tsom keeps the library's caps on size, and a file past a cap fails.

**The frontmatter of a Markdown file can state claims too.** yidam reads it in the same way. tsom reads it as a YAML
document when it has a `claim`, or a list under `claims`, `cites` or `rests_on`. Other frontmatter is the repository's.

**`tsom adopt` rewrites the older forms once:** `rests_on` becomes `cites`, `quote` becomes `span`, `assertion` becomes
`claim`. The plank form in Markdown needs no change.

- It reads the files of each work in `tsom.toml`, and it changes only the names of those keys. Every other byte stays.
- A key is older only where it stands for the new one. `rests_on` with a plain value is the repository's own, as in the
  ledger. So is `assertion` beside `claim`, and `quote` beside `span`.
- It reads each result again before it writes. If one file cannot be rewritten, it writes none.
- `tsom adopt --dry-run` says what would change, and writes nothing.
- The repository's own code may read the older keys. tsom does not find that code. It says that the code must change.
- `tsom check` stops when it finds an older form, and names `tsom adopt`.

**Measured.** `tsom adopt` rewrote copies of two corpora: ten files of hb-96 and five of matt-huffman. Only those keys
changed. An adopted file does not pass for that reason alone. In matt-huffman, 7 of the 20 quotes leave out the bold or
the links that the node has. Its own gate allows that, and yidam does not. In hb-96, 2 of the 64 quotes are not in the
node at all.

### 5. Each claim gets its own tier

tsom compiles each anchored sentence, each quoted block and each YAML claim into one derive artifact:

```yaml
# .tsom/derive/platform/ten-points-phased-to-zero/framework.yml — generated, not committed
claim: The legislature sets the framework, so the largest changes are not local ones.
reach: attributed
cites:
  - node: actor/ohio-general-assembly
    tag: inference
    span: >-
      It is the actor that sets the property tax framework — reduction factors, the homestead
      exemption, the assessment ratio
```

- The build folder is ignored by git. It holds a `.gitignore` of its own, so the repository's file does not change.
  `yidam derive check` reads working-tree files, so it needs no commit. Each check empties the folder and writes
  it again.
- An artifact takes the label of its first footnote. A quoted block has no label, so it takes its line number:
  `.tsom/derive/platform/ten-points-phased-to-zero/line-17.yml`. So does a label that is not plain letters, digits, `-`
  and `_`. tsom writes each artifact as JSON, which is also YAML.
- The reach is the strictest that any destination of the work sets. With no destination it is `internal`, which
  admits every standing.
- yidam reports on each artifact it read. If an artifact is missing from the report, the check could not run.
- `[derive] paths` in the corpus's config names the build folder. `tsom init` adds that line (section 8).
- yidam's report gives each artifact a tier and each span a standing. tsom maps them back to a file and a line. A
  finding about a node goes to that node's cite line. A finding about the claim goes to the sentence. In YAML these are
  the lines of `node` and of the claim's words.
- One weak sentence no longer blocks its neighbours. The ledger and allen-county-ohio already work one claim at a time.
- A declared refusal in a cited paragraph must be answered. The answer is written in the footnote, or under `answers:`
  in YAML.

**Measured.** A script compiled the affordability corpus (commit `84d7cd0`) this way, and its pinned yidam 0.37.0
checked the result. yidam read the build folder, and it reported a span with one changed word. It also found that many
tags do not match:

| | Citations | Tag matches, over the paragraph | Tag matches, by yidam | By yidam, with the defect avoided |
| --- | --- | --- | --- | --- |
| `platform/` | 94 | 94 | 34 | 70 |
| `ledger/` | 80 | 80 | 35 | 40 |

The paragraph column is the rule of the corpus's own gate: a span has the weakest tag in its paragraph. A script applied
the rule, and the gate itself was not run. yidam disagrees with 105 of the 174 tags, for two reasons:

- **A defect in yidam causes 41.** A tag that opens a paragraph is given to the last sentence of the paragraph above it.
  The sentence that the author tagged gets no standing. In 4 of the 41, yidam reads `[verified]` where the corpus wrote
  `[inference]`. yidam 0.39.0 still does this. The last column comes from a copy of the corpus, changed so that no tag
  reaches back. yidam itself was not patched. Reported as
  [`rigpai/yidam#3437`](https://github.com/rigpai/yidam/issues/3437).
- **The scope of a tag causes 64.** yidam reads a tag over one sentence. The cited sentence has no tag of its own, so it
  counts as open. This is open question 15.

tsom reports what yidam says, so these documents fail `tsom check` until both are settled. tsom does not work around the
defect, because it computes no standing.

### 6. Figures use yidam's blocks

A figure in prose is a `REGEN` block that `yidam regen` rewrites and `yidam regen --check` holds:

```markdown
stable up to <!-- REGEN: yidam signal reach/tailwater delay_max_s -->0.75<!-- /REGEN --> s
```

tsom adds nothing here. It offers the block in the editor and runs yidam's check.

### 7. A work, and where it goes

`tsom.toml` at the repository's root names each work and each destination:

```toml
suggestions = false         # no text here goes to a model. Without this line, a writer may ask one

[work.platform]
files = ["platform/*.md"]

[destination.site]
reach = "attributed"        # public | attributed | internal, yidam's three
format = "html"
requires = ["limits"]       # keys or sections that must be present and not empty
works = ["platform"]        # the works that go there. Without this line, every work does
```

- A work is an ordered list of files. A section is a heading and what is under it.
- A destination sets the reach its claims are held to, and its output format. It holds only the works that go there.
- `requires` names what each file must have. In YAML it is a key at the top of the document. In Markdown it is a key of
  the frontmatter, or the words of a heading. Capitals count in a key, and not in a heading.
- A section is empty when it holds only headings, comments and footnotes. A key is empty when no value is under it.
- A file that states no claim is not held to `requires`. A folder's `README.md` is often such a file.
- tsom finds these parts itself, because yidam does not read them. It says that a part is there, and never that it is
  good.
- A claim weaker than the reach is reported by sentence, from yidam's `derive-beyond-reach`.
- First formats: Markdown, HTML and a JSON feed. Citation styles and PDF come with papers and testimony.
- The sources list is generated. tsom follows each cited node to its catalog entries, and adds each direct citation.
- Full bibliographic data goes in a `csl:` block in a catalog entry's frontmatter. yidam's schema allows extra keys.
- Typography is applied only at render time. A span matches on everything but whitespace, so curly quotes would break
  it.

### 8. The app

tsom is a desktop app: a native window (Tauri) around a web interface, with the engine built in. It opens a project and
shows three things side by side: the documents and their outline, the page, and the evidence for the sentence in hand.

**The page is rich text.** No Markdown is visible. The app keeps the document as a tree, and an anchor is one object in
that tree that the writer cannot type into. Its quoted words are copied from the node and never reformatted.

**The file stays Markdown.** The app writes section 2's form with one fixed writer, so the same document always gives
the same bytes and a change to one sentence changes one place in the file. A file written by hand is read, and kept as
it was wherever the app can do so. What the app cannot show as rich text, it shows as it is and does not rewrite.

**The evidence panel** shows, for the sentence in hand: the node's words, their standing, the source passage, any
refusal that needs an answer, and whether each destination admits the claim. This is the sentence beside its source on
one screen, which no audit so far had.

**What the writer can do**

| In the app | Underneath |
| --- | --- |
| Cite: search the corpus, pick a passage | Adds an anchor (section 2 or 3) |
| Answer a refusal | Copies the refusal to the footnote, and the writer types the answer (section 2) |
| Accept or dismiss a suggestion | Section 10 |
| Insert a figure from the corpus | A `REGEN` block (section 6) |
| See what changed in the sources | The engine's status: sentences that a corpus change breaks or weakens |
| Repair a broken anchor | Shows the old words and the node's paragraph now, and proposes a new passage |
| Drag a section, split or join documents | Moves text with its anchors |
| Rename a concept | Runs `yidam rename`, then rewrites every anchor in every work |
| Preview and publish to a destination | Section 7, and a record of what went out with the corpus commit |

- **A broken anchor is never repaired without a person.** yidam's prelude says the repair is never to re-quote.
- **The app never writes a node.** Changing the corpus is its keeper's work, in yidam's own tools.
- The app's own checks cover only form: a marker with no definition, a definition with no marker. It marks a sentence
  that carries a figure and no anchor as information, never as a failure.

**The engine also runs without a window.** `tsom check` is the same engine as a command, so a repository's CI can hold a
manuscript to the same gate. `tsom init`, run once by the corpus's keeper, adds `tsom.toml` and the `[object]` and
`[derive]` lines. `tsom adopt` rewrites the older citation forms once (section 4).

`tsom init platform` names a folder, and makes it a work of the same name. The work holds the Markdown files and the
YAML files that the folder has. When `tsom.toml` exists, `tsom init` takes no folder and adds only the lines that
`.yidam/config.toml` lacks. It changes nothing else in either file.

`tsom check` uses yidam's exit codes:

| Code | Meaning |
| --- | --- |
| `0` | The check ran, and every gate passed |
| `1` | A gate ran, and the manuscript failed it |
| `2` | The check could not run |

A command that is not built yet exits with 2.

### 9. How tsom uses yidam

- tsom runs the corpus's pinned `yidam` as a subprocess, with `--format json` and `--root`.
- It looks for the binary in the repository's `.yidam/bin`, then an explicit setting, then `PATH`, then mise shims. The
  setting for the command is `YIDAM_BIN`, which yidam's own launcher reads.
- **If it finds none, it fetches the release the corpus pins**, and checks its published checksum. A writer who avoids
  git cannot install yidam. This departs from yidam's rule for editors, "never bundle, download or build one". It keeps
  that rule's purpose: the corpus's pin still decides which yidam speaks. It needs yidam's owner to agree.
- It reads `format_version` first. On an unknown major version it says so and gives no verdict.
- It takes no dependency on yidam's Rust crates. RFC-0099 leaves them outside the 1.0 promise.
- It ignores unknown report fields, and treats an unknown value as unknown.

**What this asks of yidam.** One change, filed there as its own RFC: a derive artifact may hold a quotation of a catalog
entry (`of`, `span`, the optional `sha256`), checked by the predicate that checks a quotation property. Open with it: the
standing such a quotation gives, and whether a locator is recorded.

### 10. A model suggests, a person accepts

The writer asks for a suggestion, and the app never asks a model on its own. yidam searches the corpus with the
sentence. A model names the nodes that are worth reading, and then the sentences in them that support the writer's. It
names sentences by number, so every quotation is the node's own words.

- **Nothing is anchored until the writer accepts.** Every anchor is still declared by a person.
- **The model warns when the wording is stronger than the passage**, and offers a softer sentence. This is the fault the
  audits found most often. It is a job of its own, so it also works for an anchor that is already there.
- The model never decides a standing or a tier. yidam does.
- A suggestion sends the sentence and passages of the corpus to the model's provider. A project can turn suggestions
  off, and paths listed in `.yidam/private-paths` are never sent.
- **The first release uses the writer's own API key**, kept in the system's keychain and never in a file or the
  repository. rigpai runs no servers for it.
- With no model, the writer still cites by search and pick.

### 11. A project without git words

A project is a repository that holds a corpus and its manuscripts. The app clones it, and the writer never sees a git
word.

| The writer sees | Underneath |
| --- | --- |
| Open a project | Sign in to GitHub, clone |
| Saved | A commit on the writer's own draft branch |
| Versions | The history of that branch |
| Get the latest sources | Fetch and merge the main branch, then the engine's status |
| Send for review | Push, and open a pull request |
| Published | The pull request was merged |

- The app commits only manuscript files. Those paths are in `[object] paths`, so the corpus's commit vocabulary does
  not apply to them.
- When two people changed the same paragraph, the app shows both and the writer chooses. It never shows conflict marks.
- A writer with a checkout of their own can open the folder directly and keep using git.

## What this does not touch

- The corpus's model, its classes, its checks and its commit vocabulary.
- Editing the corpus. tsom reads nodes and never writes one.
- Several people typing in one document at once. Review goes through pull requests.
- yidam's reading page for claims beside their sources (yidam RFC-0103, Draft). The evidence panel shows the same
  material to a writer. The two should share what they can.
- Selection: what a document left out. No gate can see it. `examined_not_used` stays a required, hand-written key.
- Whether a source supports a claim. The app shows the sentence, the passage and a model's warning. A person rules.

## Alternatives considered

- **A local web app**, as `yidam-edit` is. No installers or signing. It does not feel like a writing app, and it needs a
  terminal to start.
- **A hosted web app.** It reaches a writer with nothing installed. It needs accounts and a server that holds
  repositories.
- **An extension for an editor, or a language server.** Least to build, and only for people who live in that editor.
- **Styled Markdown in place of rich text.** The file is exactly what was typed, so nothing can be reformatted. Writers
  who avoid git also avoid Markdown.
- **A model that drafts whole passages.** The most automated, and the most likely to outrun its sources.
- **Spans in frontmatter.** yidam could check the file with no compile step. The words sit far from the sentence, and a
  moved paragraph leaves them behind. One file would also have one tier.
- **A refusal on one line with its key**, as `refusal: It does not…`. Shorter. The corpus's words then look like the
  writer's.
- **An answer with no copy of the refusal.** The least to write. tsom would have to find the refusal in the node, and
  an answer would pass to a new refusal that the writer never read.
- **Only quoting the refusal as a second anchor.** It needs no new form, and it already works. The reader sees the
  refusal, and never why the sentence survives it.
- **A sidecar file of spans.** The file is cleanest. Each change is split over two files that can fall out of step.
- **One tier for each file or section.** Simpler. One open sentence then blocks every settled sentence beside it, which
  a decision record in a reference corpus already found too blunt.
- **yidam's JSON span records** (`[[derive.records]]`). They check a span and its tag. They carry no reach and no
  refusals, which are the parts a document needs most.
- **Sources only through nodes.** Stricter, and nothing leaves without passing the corpus. Memos that cite a page of a
  report directly could not be written.
- **A check of quoted words inside tsom.** It would work sooner. It would be a second implementation of a yidam
  predicate, and yidam's RFC-0016 names that as the failure to avoid.
- **Chapters as nodes.** yidam wants nodes small, and its walkthrough rejects a class that would copy the book.

## Open questions

1. The standing of a direct quotation. Proposed: a checked quotation of an obtained source counts as verified for what
   the source says. A bare reference gives no standing, so a sentence that has only bare references counts as open.
2. **Answered: yes.** yidam's `[derive] paths` accepts a folder that starts with a dot and is ignored by git. Tried with
   `.tsom/derive` and yidam 0.37.0 (section 5).
3. **Answered: under one second.** `derive check` took 0.8 seconds over 950 generated artifacts on one Mac. They were
   the 95 cite lines in `platform/`, ten copies of each.
4. **Answered: below its anchor, as `refusal:` and `answer:`.** How an answer to a refusal is written in a footnote
   (section 2).
5. The words a locator may use: page, section, paragraph, clause.
6. The citation-style processor, for the papers phase.
7. Whether the engine's status can rest on yidam's two-revision reading (yidam RFC-0085) or needs its own comparison.
8. A house-style check (terms, sentence length, reading level), as one reference corpus keeps in code. Later.
9. Whether rigpai later runs a model service, so that a writer needs no key of their own. It would need accounts,
   billing and servers.
10. How the app signs in to GitHub: a GitHub App owned by `rigpai`, with the device flow.
11. Which systems the first release supports, and the code signing each needs. macOS needs an Apple Developer ID and
    notarization.
12. **Answered: all of it but the words that the writer changed.** How much of a hand-written file the app can keep byte
    for byte. The engine puts back only the blocks that changed (step 2 in pieces).
13. **Answered: ProseMirror.** The rich text engine. It holds a document to a schema, and it runs under the app's content
    policy in the web views of macOS and Linux (step 2 in pieces).
14. Where tsom reads the corpus's pin of yidam from (section 9). A corpus can name a version in `mise.toml`, with its
    hashes in `mise.lock`.
15. How much text a tag covers: its sentence, as yidam reads it, or its paragraph, as the affordability corpus's gate
    does (section 5). Either yidam changes its rule, or the corpus tags more of its sentences. tsom cannot settle it,
    because it computes no standing. The affordability corpus is the unusual one: 88% of its tagged paragraphs open with
    a tag, against 4% to 8% in the other three reference corpora. Their citations are not checked yet. The defect in
    section 5 is a separate matter, and yidam should fix it whatever the answer here. Asked as
    [`rigpai/yidam#3438`](https://github.com/rigpai/yidam/issues/3438).
16. Whether a sentence may be checked against a source that the corpus keeps, and not only against the node's words. The
    model would then read pages that no anchor quotes.

## Build order

1. The engine, with `init`, `check` and `adopt`, proven on the affordability planks and ledger. `init` comes first,
   because yidam reads the build folder only when `[derive] paths` names it. The proof is that tsom gives each of
   yidam's findings at the right file and line. It is not that the documents pass, which waits on section 5.
2. The app opens a folder: the page, the evidence panel, citing by search and pick, and the check. The pieces are below.
3. Suggestions from a model. The pieces are below. They go on only if the first one passes its measure.
4. Projects without git words: sign-in, save, versions, latest sources, review.
5. What changed, repair, and moving and renaming in the app.
6. Destinations: preview and publish to Markdown, HTML and a JSON feed.
7. Direct quotations checked, after the change in yidam. Citation styles and PDF.

Steps 1 to 4 are the first release. Step 2 is usable by a person with a checkout before step 4 exists.

### Step 2 in pieces

Each piece is one pull request, and the app is usable after each from the second on.

| | Piece | It is done when |
| --- | --- | --- |
| 2.1 | **The engine gives a document as a tree.** Blocks, sentences, anchors and answers, each with its place in the file. The check also gives each claim's tier and each span's standing, as yidam said them. | Every manuscript of the reference corpora reads, and the blocks put back together are the file, byte for byte. |
| 2.2 | **The app reads.** Open a folder, pick a document, read the page, choose a sentence and see its evidence. The check runs on opening and on request. Nothing is written but the build folder. | A writer can walk through each sentence of a plank beside its source, and each finding is at its sentence. |
| 2.3 | **The engine writes one change.** It takes the blocks that changed and puts them into the file. | One changed word changes one line in a file, tried on every paragraph of the reference corpora. |
| 2.4 | **The page is editable.** Type, format, undo and save. The check runs after each save. | A writer edits a real plank and saves it, and `git diff` shows only the lines that they edited. |
| 2.5 | **Cite and answer.** Search the corpus, pick a passage, and add it as an anchor. Copy a refusal and type its answer. Until then, a footnote is kept as it is. | A new sentence gets an anchor that yidam passes, with no Markdown typed. |

**How a file is kept (2.1 and 2.3)**

- The app saves when the writer asks, and never while they type. Until step 4, git is the only history.
- The engine reads and writes Markdown. The page holds only the tree, and sends back the blocks that changed.
- A block that did not change keeps its bytes. The engine never writes a whole file again.
- In a block that changed, the words that stayed keep their line breaks and their markup. New words add no line break,
  so a line can grow long. The engine never breaks the lines of a paragraph again.
- The page sends a range of blocks and what stands there now: headings, paragraphs, quotations, rules, and blocks kept
  as they were. A split, a join, a move and a deletion are all such a change. The page need not say which word was
  where.
- A word that the writer types is never markup. The engine escapes as little as it can, so `[open]` stays as typed, and
  yidam still reads it as a tag.
- Before it writes, the engine reads the new text again. If that is not the document on the page, it writes nothing.
- Markdown cannot hold everything that a page can show. Bold or italic words need a space beside them when they start or
  end with a punctuation mark, and a heading after `#` has no line break. The engine refuses such a block, and
  names its line.
- A change may not alter a block that the writer left alone. So the engine refuses to delete a link's address while a
  link still uses it.
- If the file changed on disk after it was opened, the engine writes nothing, and the app says so.
- The engine writes only a file that a work in `tsom.toml` names, and never one under `.yidam`.
- The page shows a table, a list, a code block, an image, raw HTML or frontmatter as it is in the file. These are not
  editable in step 2.

**How the page is edited (2.4)**

- ProseMirror holds the headings, paragraphs, quotations and rules. Every other block, each anchor in the flow and each
  footnote is one piece: the writer can move, copy or delete it, and cannot type in it.
- The page compares its blocks with the file's and sends only those that differ. With nothing to send, it saves nothing.
- After a save the page stays as it was, with the writer's place. What they typed during the save waits for the next
  one.
- An undo can go back past a save, and it changes the file only at the next save. There is one exception. When a save
  takes a piece that cannot be edited out of the file, the page forgets what came before. It never knew how that piece
  was written, so it could not put it back. Since 2.5 this does not hold for an anchor, or for a footnote of only
  anchors and answers. The engine writes those again in its own form.
- A claim keeps its verdict only while the check has read the text in the file. After a save the check runs again.
- A paste keeps only what the page can hold. A footnote's marker stays on its own page, and an anchor from another page
  arrives as a quotation. So a paste never adds an anchor that the writer did not choose there.
- The engine says when it would refuse every change to a file, and why. The page then shows the file and does not let
  the writer type.
- The app asks before it drops words that are not saved: when another document or folder opens, when the window closes,
  and at Quit in the app's menu. macOS gives the app no chance to ask at Quit in the Dock, at log-out or at shutdown.
- "Check again" keeps words that are not saved.

**How a sentence is cited (2.5)**

- The writer puts the cursor in a sentence and chooses Cite. The panel then searches the corpus with `yidam retrieve`.
  The sentence is the first query. The writer can change it, and a new search starts when they ask for it.
- yidam ranks the nodes. tsom shows its order and adds nothing. When yidam finds nothing, the panel gives its reason.
  When yidam had no index, and so compared words and not meanings, the panel says that too.
- The writer opens a node and picks its words. The panel shows the description and each property of the node, in
  paragraphs and sentences. They pick one sentence or some that stand side by side, and can keep fewer words of them.
- A quote stays in one paragraph, because yidam gives a standing to nothing wider. A tag at either end of a sentence,
  such as `[verified]`, is left out. One between two picked sentences stays, because the words must be the node's.
- The writer can cite the words in a footnote, or quote them in the text. These are the two forms of section 2.
- The marker goes where the sentence ends. With some words selected, it goes after those words. Beside another marker it
  supports the same words. The footnote goes below the paragraph, after the ones that are there.
- The label is the node's name, with a number when the manuscript has that label already.
- The anchor has no tag. A tag states a standing, and yidam gives that.
- Nothing is written until the writer saves. The check runs after the save, as it does after each one.
- When the cited paragraph holds a refusal that the node declares, the panel shows it at once, and the writer can answer
  it there. For an anchor that is in the file, it offers the answer when yidam asks for one. An answer that was given
  can be changed.
- When the writer saves before they answer, the panel stays open with what they typed, and says that
  yidam asks for an answer. It shows any other finding on the new anchor in yidam's words.
- The refusal's words come from the node. yidam's finding gives only the start of them.
- An answer holds no reference to a source, such as `[@key]`, because the check would read it as one.
- The engine writes each anchor and answer in one fixed form, with the line breaks that the node has. Before it writes,
  it reads the new text again, as for any other change.
- The page sends a footnote with all its notes. The engine copies each note that the file has, and writes only the
  others. So an answer that changes leaves the rest of its footnote as it was.
- An anchor in the flow has no place for an answer, as section 2 says. The panel tells the writer to cite the words in a
  footnote instead.

**How the evidence panel is filled (2.2)**

| It shows | From |
| --- | --- |
| The quoted words, and the node's text around them | The anchor, and `yidam show` |
| The standing, the tier and every finding | `yidam derive check` |
| The catalog entries that the node names | `yidam claims --node` |
| The refusals and their answers | The footnote, the check's findings, and the node's `refuses` |
| Whether each destination admits the claim | The check, once for each reach that the work's destinations set |

The passage inside the source document is not in step 2. No yidam command found so far gives it. yidam gives the catalog
entries of a whole node, and not of one passage, so the panel says that the passage may rest on only some of them.

**How the app is built**

- A command in `app/src-tauri` only passes a call to the engine, and it never holds up the window.
- The app uses the vendored tsom bundle for its layout, type and controls. Its page style is for sentences that are
  buttons, and not for text that a person edits.
- The Evidence and Cite panels are built from the bundle's parts, which v0.10.0 added: `EvidenceQuote`,
  `EvidenceRefusal`, `EvidenceAnswer`, `EvidenceFinding`, `EvidenceSource`, `FactList` and `StandingMarker`. Only
  yidam's standing is a `StandingMarker`. The tier and an anchor's tag are not standings, so each is a plain `Badge`.
- The frame of both panels is the app's own. Since v0.10.0 the bundle's `EvidencePanel` takes any parts as children. But
  its heading is always "Evidence", and it has no place for the buttons beside the heading. It also takes no class or
  ref, and the app needs them to keep the panel in sight and to move the writer to it.
- Picking words is the app's own too. The bundle's `PassagePicker` picks one whole passage from a list. The writer here
  picks sentences that stand side by side.
- ProseMirror holds the page in 2.4. It was tried first under the app's content policy, in the web view of macOS and of
  Linux (WebKitGTK 2.52). Typing, formatting, undo and paste worked in both, and the policy blocked nothing of it.
- Citing was tried in 2.5 on the affordability corpus, with yidam 0.39.0. A search of its 1,599 nodes took 0.7 seconds,
  and not the 2 to 3 that were measured for the plan. The engine wrote each of the 50,244 sentences that the panel can
  offer there into a footnote, and read it back. yidam found every one of the 5,582 that it was asked about, which is
  one in nine.
- yidam reads a tag as the standing of the words before it. Where a node puts the tag first, yidam can give a picked
  sentence another standing than its author meant. The panel shows yidam's.
- The toolbar, the questions and the notices are the bundle's `Select`, `Button`, `Tooltip`, `Dialog` and `Toast`. The
  search is its `SearchField` and `SearchResults`, and the field for an answer is its `Textarea`.
- The page gets tests of its own, in the `check:app` task. A recorded project stands in for the engine, so the page can
  be seen and tested in a browser. The project is `app/example`, and it is invented. A test holds the recording to what
  the engine says.
- The engine opens only a file that a work names. The page opens no address that a manuscript links to. It shows the
  address instead.

**Measured for this plan**

- **How much is editable.** Of 1,260 blocks in the Markdown of three corpora, 1,222 are headings, paragraphs, quotes,
  rules and anchors. The other 38, or 3%, are lists, tables, code and raw HTML. Every anchor there is in the flow.
- **Why the engine keeps line breaks.** 678 paragraphs run over more than one line. Breaking them again at the file's
  own width gives the same bytes for 468. The other 210 would change with no edit.
- **What one changed word changes**, over the 1,029 headings, paragraphs and quotations of the same three corpora, as
  they are now. Each of 47,249 words was replaced on its own. In 47,208 cases one line changed. The other 41 were
  refused, because the new word touched bold or italic words that start or end with a punctuation mark.
- **How long yidam takes**, over 1,599 nodes on one Mac: 0.1 seconds to show a node, 0.3 to check 58 claims, and 2 to 3
  for a search with no index. So the check can follow each save. A search starts when the writer asks, not at each key.

**Left out of step 2:** editing YAML documents, which the app shows with their evidence; figures; lists and tables;
git; a model; and fetching a yidam.

### Step 3 in pieces

A model does two jobs. It finds the words that support a sentence, and it warns when a sentence says more than the words
that it cites. Each piece is one pull request.

| Piece | What it adds | Done when |
| --- | --- | --- |
| 3.1 | **The engine asks, and a measure judges it.** The request, the answer and every way that it can fail. `mise run measure` runs it over claims that people already cited. The app does not change. | The measure passes the bar below, or step 3 stops here. |
| 3.2 | **The key and the writer's consent.** A place to give a key, test it and take it away. A notice of what is sent. A switch for the project. | The app never shows a key again, and none reaches a file or a log. With no consent, nothing is sent. |
| 3.3 | **Suggest a passage.** In the Cite panel, the model's passages stand above yidam's results. | A writer cites a real sentence from a suggestion, and yidam passes it. |
| 3.4 | **Check the wording.** For a sentence with an anchor, the panel shows the model's warning and a softer sentence. | The warning finds overstated sentences that it was not built on, and seldom warns about a fair one. The numbers for both are set here before it is built. |

**How a passage is suggested**

1. The writer puts the cursor in a sentence, chooses Cite, and then chooses Suggest.
2. yidam searches the corpus with the sentence, as in 2.5. The engine keeps the first ten nodes.
3. The first request holds the sentence and the passage that yidam found in each node. The model names up to three nodes
   that are worth reading, or none.
4. The engine reads those nodes whole, and cuts them into numbered sentences, as the panel does.
5. The second request holds the sentence and the numbered sentences. The model answers with numbers, or with none.
6. The engine turns the numbers back into the node's words. The writer picks one of them, as in 2.5, or none.

- **The model never writes a quotation.** It answers with numbers, so it cannot change a word or invent one. The engine
  drops a number that it did not send.
- **"None" is a good answer.** The panel then says that the model found no support, and shows yidam's results.
- The model gives one short reason for each passage. The panel marks it as the model's words. It never goes into a file.
- A suggestion has no standing and no score. yidam gives the standing after the save.
- A suggestion for a sentence that has changed since is thrown away.

**How the wording is checked**

- The writer asks for it, on a sentence whose anchor is in a footnote. The request holds the sentence, and the whole of
  each node that it cites, with the refusals that the node declares.
- A sentence fits when a node that it cites says as much, anywhere in it.
- The model answers that the sentence fits or that it says more. Then it names the words that go too far, and gives one
  short reason. It can offer a softer sentence. "The plan for 3.4", below, says what the engine drops.
- If a cited node is private, or cannot be found, nothing is sent.
- The writer can take the softer sentence. It is then an edit like any other: undo takes it back, and nothing is written
  until the writer saves. The anchors stay.
- A warning is never a verdict. It is not counted with the claims that fail, it does not stay after the sentence
  changes, and `tsom check` never shows one or asks a model.

**What is sent, and when**

- Nothing is sent until the writer chooses Suggest or Check the wording. The app never asks a model on its own.
- The first time in each project, the app shows what it will send and to whom, and asks. The answer is kept with the
  app's settings on that computer, and not in the repository.
- Only the texts named above are sent. No file name, no path, no node's name, and nothing about the writer. The library
  adds its own version, and the kind of operating system and processor.
- `suggestions = false` in `tsom.toml` turns both jobs off for everyone who opens the project.
- `.yidam/private-paths` is read again for each suggestion. A manuscript below one of its paths is never sent, and
  neither is a node. If the file cannot be read, or a line in it is not a path that tsom can apply, nothing is sent. The
  panel says which of these it was.
- **So a corpus whose manuscripts are private gets no suggestions.** One reference corpus lists all of its own there.
- The engine makes the request, and the page does not. The page's content policy stays as it is.

**The model and the key**

- The first release uses Claude, through Anthropic's own Rust library, pinned to an exact version. The library is in
  beta. 3.1 checks its licenses with `check:deny` before anything is built on it.
- The engine asks for an answer in a fixed JSON form. It still checks the answer, because a model can stop early,
  decline, or miss the form. Each of these gives "no suggestion" with its reason, and has a test.
- tsom asks Claude Sonnet 5.6. It is the cheapest model that passes the bar for 3.1, below. The writer does not choose a
  model.
- Anthropic says that it [deletes what the API gets within 30
  days](https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data), with exceptions
  that it lists, and that it [trains no model on what it keeps without
  permission](https://platform.claude.com/docs/en/manage-claude/api-and-data-retention). The notice links to those pages
  and promises no more.
- The key is kept in the macOS Keychain, or in the Secret Service on Linux. The page sends it once, and after that
  learns only whether there is one.
- The tests never ask a model. They read answers written by hand, and the browser example shows the same ones.

**How the key and the consent work (3.2)**

"Suggestions", beside "Check again", opens one dialog. It holds the notice, the switch and the key.

- **The notice is the engine's.** It says what is sent, to whom, what it costs, and what Anthropic says that it does
  with it. The engine gives the page those words, so that they stand beside the code that sends. Its links open in the
  writer's own browser. The engine gives their addresses, and the app opens no other.
- **The switch is the writer's consent, for one project on one computer.** It starts off. The app keeps the folder's
  path, and the words of the notice that the writer agreed to, in `settings.json` in its own settings folder.
- **A new notice asks again.** The consent counts only while the notice has the words that the writer agreed to. A
  project that moves to another folder also asks again.
- **A project turns suggestions off for everyone in `tsom.toml`.** The dialog then says so, and the switch cannot be
  turned on. The app shows that line, and does not write it, because it is a decision for all who share the repository.
- The dialog also says when the open document is private, or when `.yidam/private-paths` cannot be applied.
- **The engine holds the gate, and not the page.** Before each suggestion it reads `tsom.toml`, the private paths and
  the consent again, in that order, and then the key. If one of them refuses, nothing is sent. If `settings.json` cannot
  be read, there is no consent.
- **The key is in the system's store and nowhere else.** Its service is `ai.rigp.tsom`, and its account is
  `anthropic-api-key`. One key serves every project. To learn whether there is one, tsom asks for the entry and does not
  read the key.
- The page empties the field as soon as it sends the key. No answer and no error of the engine holds a key, or a part of
  one. The store's library can put a secret in an error, so the engine writes its own words for those.
- **"Test the key" asks the provider about the model.** It sends the key and the model's name, and no text. It costs
  nothing, and needs no consent, because nothing of the project goes with it. It does not show whether the account has
  credit, and the dialog says that.
- "Take the key away" removes it from the store. It does not end the key at Anthropic, and the dialog says that.
- `mise run measure` does not use the dialog's key or consent. A person runs it, with a key in the environment.
- The store is reached through `keyring-core` and one small library for each system.

**How a suggestion looks in the panel (3.3)**

"Suggest" stands in the Cite panel, below the sentence and above the search. Nothing is sent before the writer chooses
it.

- **With no consent or no key, it opens the "Suggestions" dialog and sends nothing.** The writer then chooses Suggest
  again. The dialog never goes on by itself, because the writer may have opened it only to read.
- **The sentence that is sent is the one on the page now.** The writer can go on typing. The passages show only while
  the sentence has the words that were sent. When it has others, the panel says so and shows none.
- Only one request runs at a time. The writer can search, and open a node, while the model reads.
- **Each passage shows the node's own words, the node, and the model's reason.** The panel says that the reason is the
  model's. It gives no standing and no score.
- **Choosing a passage opens its node, with those words picked.** From there it is as in 2.5. The writer sees what stands
  around the words and what the node refuses. They can pick others, keep fewer, or go back. Only "Cite in a footnote"
  and "Quote in the text" put an anchor on the page.
- The words to cite, and the buttons, stand right below the paragraph that holds them. In a long node the writer then
  sees both. It is so for words that the writer picks by hand too.
- **The node is read again then.** If it no longer has those words in that place, the panel says so and picks none.
- "No support" names how many nodes the model chose from. If yidam found none that can be sent, no model is asked, and
  the panel says that instead.
- The panel names the nodes that were too long to read whole, and those that were not sent because they are private.
- The browser example reads its suggestions from `app/example/suggestions.json`, which a person wrote. A test holds them
  to the engine's form, and to the words of the example's nodes.

**What came of 3.3.** On 2 January 2027 the owner cited one sentence this way, in the macOS app, with their own key and
Claude Sonnet 5.6. They worked on a copy of the affordability corpus. yidam 0.39.0 passed the new claim. The copy went
from 152 claims to 153, and 94 failed both before and after.

- The sentence was written for the trial, about something that the corpus was known to hold. So this shows that the
  steps work from end to end. "What Claude Sonnet 5.6 did", below, shows how often a suggestion is good.
- It says nothing of how the panel serves a sentence that the corpus does not support.

**The plan for 3.4** (Status: accepted)

3.4a is done: the measure passes. "What the ledger showed", below, gives the numbers, and one fault. "A node that is too
long" settles it. "How a warning looks in the panel", below, is the plan for 3.4b. 3.4b is done too, and "What came of
3.4b", below, tells of its trial.

*What changes in the design*

- **The request holds the whole of each cited node, and not only the paragraph around the quotation.** People often
  quote a node's title, and the figure stands in another property. Of the 43 ledger claims that hold figures, the
  paragraph has none of them for 16. A model that saw only the paragraph would warn about claims that are fair.
- **A sentence fits when a node that it cites says as much, anywhere in it.** Arithmetic on the node's figures, and fair
  rounding, fit too. Whether the writer quoted the best words is another question, and 3.4 does not ask it.
- **Short values are sent too**, each with the name of its property. Many nodes keep their figure in one, such as
  `value: 52.4`. The engine sends only what stands under `description`, `properties` and `refuses`. It does not send the
  label or the links.
- **Each cited node is read whole.** When they are too long together, nothing is sent, and the panel says so. See "A
  node that is too long", below.
- **If a cited node is private, or cannot be found, nothing is sent**, and the panel says why. With a part of the
  evidence missing, a warning would mean little.
- **The model names the words that go too far, and they must be words of the sentence.** The engine drops a warning that
  names others. The panel then says that the wording was not checked, and not that the sentence fits. Otherwise it
  shows those words, and one short reason, marked as the model's.
- **A softer sentence holds no figure that is not in the sentence or in a cited node.** If it does, the engine drops it
  and keeps the warning.
- "Check the wording" shows for a sentence whose anchor is in a footnote. A quotation in the flow is the node's own
  words, so there is nothing to check. A YAML file is not edited in the app, so it has no button either.
- The notice must say that this job sends whole nodes. So each writer is asked to agree again.

*The two pieces*

| Piece | What it adds | Done when |
| --- | --- | --- |
| 3.4a | **The engine checks the wording, and the measure judges it.** The app does not change. | The measure passes the bar below, or 3.4 stops here. |
| 3.4b | **The panel shows the warning.** The button, the words that go too far, the reason and the softer sentence. | A writer rewords a real sentence after a warning, and yidam still passes its anchor. |

*The bar*

The measure uses the 58 ledger claims twice: as they are, and with one change that makes each say more than its nodes.

1. **Does it find an overstated sentence?** An answer is good when it warns, and names words that the change made too
   strong. An answer that also names more than half of the other words is not good, because it points at nothing. At
   least three in four are good: 44 of 58.
2. **Does it leave a fair sentence alone?** A person reads every warning about a claim as it is. A false warning is one
   that the person does not agree with. At most 5 of the 58 claims get one, which is fewer than one in ten.
3. **Is it quick?** Half of the answers take less than ten seconds.

The second number is the stricter one. A writer can live with a check that misses some faults. They stop reading one
that is often wrong.

**The softer sentence has its own bar.** A person reads the first 20 that the model offers for the changed claims. At
least 15 say no more than the node, and still make the writer's point. If fewer do, 3.4b shows the warning alone.

*How the changed claims are made*

- **They are made because real ones are few.** Two audits of 80 claims each found 7 that were overstated. Those claims
  stand in nodes and rest on outside sources, so they cannot be used here. In the ledger's history, only two claims were
  reworded under the same quotations.
- **Each claim gets one change, of one of four kinds**, in about equal number. The audits' seven show the first three:
  a part told as the whole; a size or a degree made greater; a judgement that the node does not make. The fourth is a
  limit, a doubt or an estimate that is left out. A cause that the node does not state counts as the third.
- **Claude Opus 5.6 drafts the changes, and a person rules on each one.** The person sees the claim, the change, the
  words that go too far, and the node's words that show it. A draft that they refuse is written again, once. If that is
  refused too, the claim leaves the first question, and the bar stays at three in four of those that are left.
- **All of this is settled before the check is asked about any ledger claim.**

*What keeps the measure honest*

- **The request is not built on the ledger.** It is written and tried on at least 20 sentences about `app/example`.
  Claude drafts them, and the owner agrees to each. Half are fair, and they are kept in this repository. After the
  ledger is asked, nothing changes.
- A request that is improved after that must be measured on other claims.
- **The person judges by the nodes, and not by the quotation alone.** They see the whole of each cited node that is
  short. Of a long one they see the quoted paragraphs, the ones beside them, and each that holds a figure of the words
  to judge. They can open the file for the rest.
- Claude Sonnet 5.6 goes first. If it does not pass, the owner decides whether to ask Claude Opus 5.6.
- The claims, the changes and the marks stay out of this repository, as in 3.1.

*What the trial on the example found*

The owner agreed to 24 sentences about `app/example`: 12 that are fair, and three of each kind that say too much. They
are in `app/example/wording.json`. Claude Sonnet 5.6 was asked about them once, for 10 cents.

- **It found 11 of the 12, and warned about none of the 12 that are fair.** Each answer took about three seconds or
  less.
- In the twelfth, its reason was right, but it named most of the sentence. So the answer is not good.
- It offered a softer sentence for 11 of the 12 that the engine could keep.
- **The request stays as it is.** One near miss is too little to change it for.
- The example is easier than the ledger. Its nodes are short, and Claude wrote both the sentences and the request.

*What the ledger showed*

Claude Sonnet 5.6 was asked all 116 questions, for 1.44 dollars. Each got an answer that tsom can use. The owner refused
4 of the 58 changes at first, and agreed to all 4 when they were written again. So no claim left the first question.

| | Result | The bar |
| --- | --- | --- |
| Finds an overstated sentence | 57 of 58 | 44 |
| False warnings about the claims as they are | 3 of 58 | at most 5 |
| Half of the answers take less than | 3.9 seconds | 10 seconds |
| Good softer sentences | 20 of 20 | 15 |

- **It misses little.** In the one that is not good, it named the right words, and most of the others too.
- **It warned about 20 claims as they are, and the owner agreed with 17.** Most of these hold a figure or a comparison
  that no cited node gives. The figure may be right, and stand in a node that the claim does not cite.
- **All 3 false warnings are about a node that was not read whole.** 11 of the claims cite one. It warned about 4 of
  them, and was wrong about 3. It said that the node lacks something, and that stood in a part that was not sent. Of the
  47 claims whose nodes were read whole, it warned about 16, and the owner agreed with all 16.
- **So 3.4b must settle what the check does with a node that is not read whole.** To say so in the panel is not enough
  when such a warning is mostly wrong. "A node that is too long", below, gives the answer.
- **The owner's first reading agreed with all 20 warnings.** Claude then searched the whole nodes for what each warning
  called missing, and showed the owner these 3. They changed their answer to each. For two, the words had been on the
  screen. For the third, the measure had not shown them. A few of the 17 are close, so 3 may be a little low.
- **The reading was too long, and that makes the softer sentences less certain.** Each item showed up to two pages of
  a node. The owner said that it was hard to compare the text after 10 to 20 items. The 20 warnings came first, and
  Claude searched the nodes for each. The 20 softer sentences all came after them, and nobody has read them again. So
  their 20 of 20 is the weakest number here.
- **A later reading is made easier.** A sitting has at most ten items. An item shows the words to judge beside the few
  passages of the node that bear on them, with the words that match marked. The rest of the node is one key away. The
  two kinds of item take turns. It was tried on the 3 warnings that the owner first agreed with and then did not. For
  each, the passage that settles it is now on the first page.

*A node that is too long* (Status: accepted)

**The check reads every cited node whole, or it does not run.** Nothing is checked from a part.

- **The limit for the check is 300,000 characters**, for all the nodes that one sentence cites. It was 40,000 for each
  node. Every node that was counted is below it: 15,794 in 32 corpora, the longest with 219,000.
- **Above the limit, nothing is sent.** The panel says that the cited nodes are too long to check, and names them.
- So an answer no longer names nodes that were read in part. There are none.
- "Suggest" keeps its limit of 40,000. It reads three nodes to find a passage, and it makes no claim about what a node
  lacks.

*Why not leave those sentences unchecked?* It is simpler, and only 20 of the 15,794 nodes are above 40,000 characters.
But people cite the long ones more: 11 of the 58 ledger claims rest on one. They are the nodes that hold an argument, so
a claim about one is easy to overstate.

*What it costs.* Most checks cost what they did. A check with a node of 41,000 to 84,000 characters costs about 3 to 6
cents, and with the longest one about 16. At the limit it is about 22. These are estimates, at 2.75 characters for each
token, which is what the ledger's questions came to. The notice says that a long node costs more.

*What must be shown first.* The ledger's result stands for a sentence whose nodes were sent whole, because its request
does not change. For a long node the request does change. So it is tried on sentences that the model was not asked
about:

1. Claude drafts ten fair sentences, two for each of the five nodes of the affordability corpus above 40,000 characters.
   Each rests on two places that stand far apart, and quotes only one. That is where the check went wrong. Claude also
   drafts one change to each, so there are 20 questions.
2. The owner agrees to each pair first. There are ten, in one sitting, shown in the easier form above.
3. **The bar:** at most 1 of the 10 fair sentences gets a false warning, at least 8 of the 10 changes are found, and
   half of the answers take less than 10 seconds.
4. It costs about 1.50 dollars with Claude Sonnet 5.6, and stops at 3.

**If it does not pass, a sentence that cites a node above 40,000 characters is not checked**, and the panel says so. The
rest of 3.4b does not wait on the result.

*What this will not show.* Ten pairs are few, and all five nodes are from one corpus. Claude drafts the sentences, and
they are not ones that a person wrote. Three of them use a figure that a ledger claim uses too.

*What the long nodes showed*

Claude Sonnet 5.6 answered the 20 questions on 2 January 2027, for 1.50 dollars. **The bar passes, so a long node is
checked like any other.**

| What | Result | What the bar asks |
| --- | --- | --- |
| Changes that it finds | 10 of 10 | 8 |
| Fair sentences with a false warning | 1 of 10 | at most 1 |
| Half of the answers came within | 5.1 seconds | 10 seconds |

- **The false warnings are at the limit of the bar.** With one more, it would not pass. Ten sentences are too few to say
  how often a writer will see one.
- **No warning called something missing that the node says.** That was the fault when a node was read in part. Claude
  looked up the reason of each of the 3 warnings, and the node holds it.
- **The model is strict about what a sentence leaves out.** It warned about 3 of the 10 fair sentences. One set a figure
  for a single year beside a figure for eight years, and did not say so. One did not say which kind of application it was
  about. One said "will be" of a sum that its node does not call a forecast.
- **The owner agreed with the first two, and not with the third.** They had ruled all ten fair before they saw a warning.
  So the check found two faults in Claude's drafts that neither of them had seen.
- The slowest answer took 11.7 seconds.

*What the owner does, and what it costs*

- **They read about 110 short items:** 24 example sentences, 58 changes, the warnings about the claims as they are, and
  20 softer sentences.
- **The 116 questions cost about 2 dollars** with Claude Sonnet 5.6, as an estimate, and stop at 4. Trying the request
  on the example costs some cents each time. One check in the app costs 1 to 3 cents, and more with a long node.

*What this will not show*

- **A made fault may be easier to find than a real one.** The result says how the check does on these four kinds.
- Some ledger claims may be overstated as they are. For 10 of the 43 with figures, some figure is in no cited node. So a
  warning there can be right, and the person's reading decides. Claims that the person agrees are overstated are
  reported beside the bar. They are the only real faults in it.
- The ledger's claims are longer than one sentence for 41 of 58. The app sends one sentence.
- It is one corpus, with one reader. With 58 claims, a result of three in four could be some ten points off either way.

**How a warning looks in the panel (3.4b)** (Status: accepted)

"Check the wording" stands in the evidence panel, for the sentence in hand. It has a part of its own, below what yidam
found and above the cited nodes. So the writer reads the warning right above the words to hold it against.

*When the button shows*

- It shows for a sentence with an anchor in a footnote, in a file that the writer can edit.
- It does not show for a quotation in the flow, for a claim that cites nothing, or for an anchor that tsom cannot read.
- It shows when yidam fails the sentence too. The two look at different things.
- A new anchor is a claim once it is saved. The button shows from then on.

*What is sent*

- **The words are those on the page now**, as with Suggest. They need not be saved.
- **A later footnote of a sentence brings the nodes of the earlier ones with it.** A footnote supports all the words
  before it in its sentence. In the example, "August flow fell by almost a third in thirty years" has one footnote, and
  "and the river may be dry by 2060" has the next. The claim of the second holds both parts, and its own anchor is only
  about the last. With that node alone, the model could call the first part too strong. So the check sends the nodes of
  every footnote in the sentence, up to the one in hand.
- The ledger could not show this, because its claims have no footnotes.
- Only one request runs at a time, for the whole app. The writer can go on writing, and can go to another sentence.

*Before the first check*

- **The notice has new words, so each writer is asked to agree again.** With no consent or no key, the button opens the
  "Suggestions" dialog and sends nothing, as in 3.3. The switch and `suggestions = false` stand for both jobs.
- The notice gets this paragraph: "When you ask tsom to check the wording, it sends the sentence, and the whole text of
  each node that the sentence cites, with what the node refuses."
- What it says of the cost becomes: "Your account at Anthropic pays. A suggestion costs about 3 cents, and a check of
  the wording 1 to 3 cents. When the cited nodes are long, a check costs more, and tsom first says how much."

*When the nodes are long*

- **Above 40,000 characters, tsom asks before it spends more.** The first click sends nothing. The panel says "The cited
  nodes are long. This check costs about 9 cents.", and the button becomes "Check for about 9 cents". The second click
  sends.
- The engine makes the estimate, from the length of the nodes, and rounds it up. It sends nothing without the writer's
  yes to that amount. If the nodes have grown since, it asks again.
- The trial of long nodes supports the estimate. It expected 1.64 dollars, and came to 1.50.
- Above 300,000 characters nothing is sent, and the panel names the nodes. That is settled above.

*What the panel says*

| What came back | What the panel shows |
| --- | --- |
| The sentence fits | "The model found no words that go too far." |
| A warning | The sentence with the words marked, "The model's reason:" and the reason, and the softer sentence if there is one |
| No answer that tsom can use | That the wording was not checked, and why. It never looks like "fits" |
| Nothing was sent | Why: a private node, a node that cannot be read, or nodes that are too long |

- **A warning does not look like a finding of yidam.** It has no color of failure, no severity and no standing. The line
  below it says: "This is a model's opinion. yidam does not check the wording."
- The words are marked by more than color, and only in the panel. A mark on the page would look like a failed check.
- With an answer on the screen the button goes, so that nobody pays twice for the same words.
- **An answer belongs to the words and the nodes that were sent.** When the sentence has other words, the panel says
  that it has changed, and hides the answer. When an undo brings the words back, the answer comes back too, and costs
  nothing.
- The app keeps the answers of the open document in memory, so the writer can go to another sentence and return. "Check
  again" drops them, because the nodes may have changed. None is ever written to a file.

*Taking the softer sentence*

- "Use the softer sentence" puts it on the page. It is one edit, so one undo takes it back. Nothing is in the file until
  the writer saves. yidam then checks the anchors, as after any save.
- **Only the words that differ change.** Footnotes, links and emphasis around them stay.
- **When a footnote, a link or emphasis stands among the words that differ, the button does not show.** The panel says
  that the writer must change those words by hand. The app does not guess where the formatting goes.
- The panel then says that the model's words are on the page and not saved. tsom does not ask the model about them
  unless the writer does.
- The writer's place on the page does not move, and the keyboard's place stays in this part of the panel.

*What it leaves out*

- **No button dismisses a warning.** The writer can pass it by. It is counted nowhere, and nothing waits for an answer.
- **No check of a whole document at once.** It would cost more, and give a list of opinions that reads like a list of
  faults.

*What holds it*

- `app/example/warnings.json` holds the answers of the browser example, as `suggestions.json` does. A person reads them
  first. A test holds them to the engine's form, and to the words of the example.
- The engine holds the gate, and not the page: the project, the private paths, the consent, the key, then the length and
  the writer's yes to the cost. Each has a test that sees it refuse and sees that nothing was sent.
- 3.4b is one pull request. The engine's part comes first, then the panel.
- **It is done when a writer rewords a real sentence after a warning, and yidam still passes its anchor.** The owner
  does this in the macOS app, on the copy of the affordability corpus from 3.3. It costs some cents.

*What this will not show*

- **A sentence that leans on the one before it may get a wrong warning.** "They take more than the mill ever did." does
  not say who "they" are, and the model gets that sentence alone. Four of the ledger's claims start with a word such as
  "That" or "Those", and none of them got a warning. But four are few, and some of them go on for more than one sentence.
  To send the sentence before it too would be another request, and the measure would have to run again. So the trial of
  3.4b asks about one such sentence, and the result is written here.
- The same holds for a sentence with two footnotes. The model has seen claims that cite several nodes, and never one cut
  from a sentence on a page. The trial asks about one of these too.

**What came of 3.4b.** On 2 January 2027 the owner checked three sentences this way, in the macOS app, with their own
key and Claude Sonnet 5.6. They worked on the copy of the affordability corpus from 3.3. All three cite short nodes.

| Sentence | What the model said |
| --- | --- |
| A claim of the ledger: "A fifth of the city's single-family housing carries a building the county appraises below thirty thousand dollars — against under eight per cent across the county." | A warning, with a softer sentence |
| One that leans on the one before it: "In the rest of the county they refused 72 of 293." | No warning, which is right |
| One with two footnotes: "A fifth of Lima's renter households have no vehicle, and just over half of its single-family parcels carry the owner-occupancy credit." | No warning, which is right |

The owner took the softer sentence and saved it. It ends at "thirty thousand dollars", and its footnote stayed. Nothing
else in the file changed. yidam 0.39.0 passed the claim, as it had before. The anchor was good both times, and only the
model said that the words went further than the node. That is what 3.4 is for.

- The first sentence is the owner's own, but it was copied from the ledger for the trial. The measure had shown a
  warning for it before. So this shows that the steps work from end to end, and not how often a warning is right.
- The other two were written for the trial. One of each kind did not get a wrong warning. That is too few to say that
  such sentences are safe.

**The bar for 3.1**

The first bar misjudged some good answers. "What Claude Haiku 5.5 did", below, says how. This bar took its place, and
was settled before another model was asked.

The measure uses the 58 ledger claims below. People chose their passages before tsom existed. It leaves out hb-96,
because that corpus marks its manuscripts private. The three picks are the passages that the writer would see.

1. **Does it find support?** The measure asks about all 58 claims, with the whole corpus. An answer is good when it has
   a pick that a person would cite for the sentence, alone or beside another. At least 44 answers are good, which is
   three in four.
2. **Does it know when there is none?** The measure asks again about the 39 claims that hold a telling figure. This time
   it takes out every node that the claim cites, and every node that holds one of its telling figures. An answer is good
   when it is "none", or when it has a pick that a person would cite all the same. At least 26 answers are good, which
   is two in three.
3. **Is it quick?** Half of the answers take less than ten seconds.

- **A telling figure** has a decimal, or three digits or more, and is not a year. The measure looks for it in the whole
  node, and not only in the passage that yidam found. Some nodes hold the same figure by chance, and are taken out too.
  That does no harm, because the search goes on until it has ten nodes that are left. All 39 claims have them.
- **A person reads the picks.** The measure does not ask about a pick that holds words of a quotation that the claim
  uses, from the node that it cites, because a person chose those words already. It lists the other picks for reading.
  The list names no model and gives no reason, and its order is mixed. A mark is kept, so that no one reads the same
  pick for the same sentence twice. For Claude Haiku 5.5, the first question would leave 93 picks of 42 claims to read.
- **Nothing changes after a result.** The bar, the claims and the two requests stay as they are until Claude Sonnet 5.6
  and Claude Opus 5.6 are judged. A request that is improved on these claims must be measured on other claims.
- **The cheaper model goes first.** Claude Sonnet 5.6 costs about 3 dollars, and Claude Opus 5.6 about 6. If the first
  passes, the second is not asked. The measure runs only when the owner asks. It reads the claims from a checkout of the
  corpus, and copies neither claims, picks nor marks into this repository.

If no model passes, step 3 stops, and the writer cites by search and pick.

**What Claude Sonnet 5.6 did**

On 2 January 2027 the measure asked Claude Sonnet 5.6 the 97 questions. The owner then read 56 picks, without the
model's name or its reasons, and would cite 37 of them.

| The bar | Claude Sonnet 5.6 | Needed |
| --- | --- | --- |
| It finds support that a person would cite | 50 of 58 | 44 |
| It knows when there is none | 35 of 39 | 26 |
| Time for half of the answers | 5.9 seconds or less | less than 10 |

- **It passes, so step 3 goes on.** No question failed. The run cost 2.75 dollars, which is about 3 cents for a
  suggestion. Claude Opus 5.6 was not asked.
- **It found the words that people chose.** For 21 of the 50 good answers, a pick holds words that the claim quotes. The
  other 29 rest on the owner's marks.
- **It says "none".** It did so for 24 of the 39. For 11 more, the owner would cite a pick all the same. Without those
  marks it would not pass this part.
- **Where it fell short.** It said "none" for 3 claims that the corpus supports. For 5 claims, the owner would cite none
  of its picks, and most of those support only a part of a long sentence.
- **This is one run, over one corpus, with one reader.**

**What Claude Haiku 5.5 did**

On 2 January 2027 the measure asked Claude Haiku 5.5 about the 58 claims, by the first bar. That bar counted only the
nodes that the claim cites. Its second run took out those nodes and no others.

| The first bar | Claude Haiku 5.5 | Needed |
| --- | --- | --- |
| A cited node is among the three picks | 19 of 58 | 44 |
| With the cited nodes out, the answer is "none" | 3 of 58 | 29 |
| Time for half of the answers | less than 3.3 seconds | less than 10 |

- **It did not pass.** One of the 116 questions got an answer of the wrong form. The suggestions took 1.56 million
  tokens in and 31,000 out, which is about 17 cents.
- **It passed over the right node.** The first three results of the search hold a cited node for 39 claims, and its
  first request named one for 26. It often named the node that defines a figure, and not the one that states it.
- **It gave weak picks.** For 8 claims, each of its reasons held a doubt, such as "gives no figure".
- **It did not find the words.** Its picks held words that the claim quotes for 13 claims. The first three passages of
  the search do so for 14, with no model, though those passages are longer.
- **The first bar was wrong in two ways.** This corpus often states one fact in several nodes. Of the 39 claims where no
  pick was from a cited node, 19 have picks that hold at least half of the claim's figures, and 16 have picks that hold
  them all. And with the cited nodes out, the picks still hold all the figures of 16 claims, so "none" was not the right
  answer there.
- **The new bar does not save it.** With those 19 claims counted as good, Haiku comes to 38, and 44 are needed. A figure
  is only a sign of support, so this is a rough count, and no person has marked the picks. Haiku is not asked again.

**Measured for this plan**

On 58 claims in the affordability ledger and 10 in the hb-96 dossier, with yidam 0.39.0 and no index. For a claim of
several paragraphs, the search used the first.

- **Search finds the right node, and puts it first less than half the time.** A node that a person cited is first for 32
  of 68 claims, in the first five for 54 and in the first ten for 59. Twenty results give 62.
- **The passage that yidam returns is often not the one that was quoted.** In the ledger, 49 claims had a cited node in
  the first ten. For only 22 of these did yidam's passage hold a quotation that the claim uses. The others quote a
  property of the node, such as `counter_account`. This is why the second request reads whole nodes. yidam searches the
  whole node, and without an index it always shows the `description` (`rigpai/yidam#3478`).
- **Whole nodes are too much for ten.** Ten of them hold 98,000 characters at the median, and up to 410,000. The ten
  passages, each cut at 4,000, hold 14,000, and three whole nodes 23,000. A node above 40,000 characters is not read
  whole. The engine sends the passage that yidam found, and the panel says so. Of the 80 ledger quotations, 15 are of
  such a node, and a higher limit may find more. It would change the request, so it waits until the models are judged.
- **People quote whole sentences.** Of 144 quotations, 97 are one or more whole sentences, 43 hold part of one, and 4
  are not in the node as it is now. So a suggestion is whole sentences, and the writer can keep fewer words.
- **What it costs, as an estimate.** Two requests were put at about 11,000 tokens, and came to 13,800 with Claude Haiku
  5.5. At the prices of December 2026 that is some 6 cents for a suggestion with Claude Opus 5.6, 3 with Claude Sonnet
  5.6, and far below 1 with Claude Haiku 5.5.
- **A small model does not know when to say "none".** Llama 3.1 8B ran on one Mac, with one request for each claim, over
  ledger claims whose quotation was in the passages sent. It picked a cited node for 9 of 13. With the cited nodes taken
  out it picked something every time, 11 of 11. This is why the bar counts "none". It is too few claims to judge the
  model.

**Left out of step 3:** suggestions as the writer types; other providers; a model on the writer's own computer; a second
passage that says the opposite; a service that rigpai runs; and any text that a model writes into a manuscript, apart
from a softer sentence that the writer takes.
