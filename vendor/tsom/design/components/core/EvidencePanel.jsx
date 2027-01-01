import React, { useId } from 'react';
import { Button } from './Button.jsx';
import { Card } from './Card.jsx';
import { EvidenceQuote } from './EvidenceQuote.jsx';
import { EvidenceRefusal } from './EvidenceRefusal.jsx';
import { EvidenceSource } from './EvidenceSource.jsx';
import { StandingMarker } from './StandingMarker.jsx';

export function EvidencePanel({ evidence, children, onAccept, onDismiss }) {
  const heading = useId();
  // Only an explicit null record means the sentence has no anchor.
  const composed = evidence === undefined;
  const suggestion = evidence?.kind === 'suggestion';
  return (
    <Card as="aside" aria-labelledby={heading} className="ts-evidence ds-stack">
      <h2 id={heading} className="ds-heading">Evidence</h2>
      {composed ? children : (
        <div className="ds-stack" aria-live="polite" aria-atomic="true">
          {!evidence ? <p>No anchor for this sentence.</p> : <>
            <div>
              <strong>{suggestion ? 'Suggested passage' : 'Anchored passage'}</strong>
              <p>{evidence.node}</p>
            </div>
            <EvidenceQuote className="ts-quote">{evidence.quote}</EvidenceQuote>
            {evidence.standing && <p>Standing from yidam · <StandingMarker standing={evidence.standing} /></p>}
            {evidence.source && <EvidenceSource label="Source" passage={evidence.passage}>{evidence.source}</EvidenceSource>}
            {evidence.refusal && <EvidenceRefusal label="Needs an answer">{evidence.refusal}</EvidenceRefusal>}
          </>}
        </div>
      )}
      {suggestion && onAccept && onDismiss && (
        <div className="ds-row ds-actions">
          <Button variant="ghost" onClick={() => onDismiss(evidence)}>Dismiss</Button>
          <Button onClick={() => onAccept(evidence)}>Accept</Button>
        </div>
      )}
    </Card>
  );
}
