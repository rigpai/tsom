Load `manuscript.css` and import the panel from `index.js`. Pass the evidence for the selected sentence.

```jsx
<EvidencePanel evidence={selected.evidence} onAccept={acceptSuggestion} onDismiss={dismissSuggestion} />
```

Use `null` for a sentence without an anchor or a suggestion. Pass both callbacks for a writer decision.
Leave them out for a read-only view. The panel reports the decision to the caller and never writes a node.
Keep the quoted words unchanged and pass through any standing or refusal from yidam.
