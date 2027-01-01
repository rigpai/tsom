Load `manuscript.css` and import the panel from `index.js`. Pass the evidence for the selected sentence.

```jsx
<EvidencePanel evidence={selected.evidence} onAccept={acceptSuggestion} onDismiss={dismissSuggestion} />
```

Use `null` for a sentence without an anchor or a suggestion. Pass both callbacks for a writer decision.
Leave them out for a read-only view. The panel reports the decision to the caller and never writes a node.
Keep the quoted words unchanged and pass through any standing or refusal from yidam.

For several anchors, pass children instead of the `evidence` prop. The panel supplies the named
aside and heading. Choose the order and wording in the application, including any navigation,
announcements or decision controls. Empty children leave the body blank while data loads.
Only the single-suggestion form provides built-in actions.

```jsx
<EvidencePanel>
  <FactList items={destinations} />
  {anchors.map(anchor => (
    <section key={anchor.id} className="ds-stack ts-anchor">
      <div className="ds-row">
        <strong>{anchor.node}</strong>
        <StandingMarker standing={anchor.standing} />
      </div>
      <EvidenceQuote>{anchor.quote}</EvidenceQuote>
      <EvidenceSource passage={anchor.context}>{anchor.source}</EvidenceSource>
    </section>
  ))}
  <EvidenceRefusal label="Refusal" node={node}>{refusal}</EvidenceRefusal>
  <EvidenceAnswer label="The writer’s answer">{answer}</EvidenceAnswer>
</EvidencePanel>
```
