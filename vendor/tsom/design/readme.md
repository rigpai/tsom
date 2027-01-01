# tsom

tsom is a writing tool for manuscripts that cite a corpus. This layer follows
[tsom RFC-0001](https://github.com/rigpai/tsom/blob/main/docs/rfcs/0001-a-manuscript-cites-the-corpus-by-span.md).

## Folio

![tsom](assets/logo.svg)

The lifted page echoes yidam’s leaf. The open spine and curved fold keep the three shapes distinct.
Use `assets/logo.svg` in the masthead at 24 px high or larger and `logo-dark.svg` on dark backgrounds.
For the symbol alone, use `logo-mark-small.svg` at 16–20 px and `logo-mark.svg` above 20 px.
Both have dark variants. The browser tab uses `favicon.svg`, which follows the system theme.
The same folder contains the wordmark, app icons and social cards.

## Writing and evidence

Import `manuscript.css` once. It includes the parent tokens and styles. Import `EvidencePanel` from
`index.js`. Use the panel beside the selected sentence and let the application own the selection.

```jsx
<main className="ts-workspace">
  <article className="ts-manuscript">{manuscript}</article>
  <EvidencePanel evidence={selected.evidence} onAccept={acceptSuggestion} onDismiss={dismissSuggestion} />
  <nav className="ds-stack ts-outline" aria-label="Outline">{outline}</nav>
</main>
```

- Use Source Serif 4 for manuscript text and quoted passages. Cap the reading column at 58ch.
  Give section headings one step more emphasis than the outline and evidence headings.
  Use Atkinson Hyperlegible Next for the outline, source locators and decisions.
- Give a selected sentence a pine tint and a line below the words. Selection only identifies the
  evidence being read. It says nothing about the claim’s standing.
- The evidence card marks the exact quote with a pine rule and keeps the surrounding passage secondary.
  Preserve the node’s exact words. Show a model suggestion separately from an accepted anchor.
  Only the writer can accept a suggestion. Only yidam gives a verdict.
- On smaller screens the outline moves above the page. At phone widths the manuscript comes first,
  followed by evidence and the outline.

Run `mise run sample` in the design repository and open `dist/sample/manuscript.html`. Select an
underlined sentence to inspect its evidence. Accept or dismiss the suggested passage, then reload to
reset the example. The material is fictional and decisions stay in memory. The preview does not call
a model, read a corpus or edit a manuscript.
