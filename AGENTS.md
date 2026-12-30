# Working rules

1. [RFC-0001](docs/rfcs/0001-a-manuscript-cites-the-corpus-by-span.md) is the design. Change the RFC before the code
   departs from it.
2. Ask the owner before you change anything on GitHub, publish a release or a package, or reserve a name on crates.io,
   npm or anywhere else. Show exactly what will be done.
3. Never create or fork `rigpai/yidam`, `rigpai/homebrew-tap`, `goedelsoup/yidam` or `goedelsoup/homebrew-tap`.
4. Everything here is public. Put no API key, token, account number or other private value in git.
5. tsom computes no verdict. yidam checks. Never copy a yidam check into tsom.
6. Run yidam as a subprocess, with `--format json`. Take no dependency on yidam's Rust crates.
7. tsom reads the corpus and never writes a node.
8. A model suggests, and a person accepts. Never add an anchor that the writer did not accept.
9. The engine is `crates/tsom-core`. The `tsom` command and the app call it. Keep logic out of `app/src-tauri`: a
   command there passes a call to the engine and returns the answer.
10. Do not write `unsafe`. Do not allow a lint without a written reason beside it.
11. Pin every tool and package to an exact version, and every GitHub action to a commit.
12. A ruleset in `rigpai/infrastructure` requires the CI jobs `Engine`, `App`, `App (macOS)` and `Supply chain` by
    name. Do not rename one. Each job runs one `check:` task from `mise.toml`, so add a check to a task, not to the
    workflow.
13. Every refusal has a test that sees it refuse. When you add a check, break it once to prove that it can fail.
14. The page loads nothing from elsewhere, and its text has a contrast of at least 4.5:1 in light and dark.
15. Do not change `rigpai/infrastructure` or `rigpai/design` from here. The tsom layer in `rigpai/design` is a later
    step.
16. Write references to yidam's issues as `goedelsoup/yidam#465`, and to its RFCs as `yidam RFC-0045`.

Run `mise run check` before you commit. Write plainly: short sentences, one instruction in each, and one term for each
thing. Say "corpus", "manuscript", "anchor" and "node", as the RFC does.
