import React, { useId } from 'react';
import { Button } from './Button.jsx';
import { Card } from './Card.jsx';

export function EvidencePanel({ evidence, onAccept, onDismiss }) {
  const heading = useId();
  const suggestion = evidence?.kind === 'suggestion';
  return (
    <Card as="aside" aria-labelledby={heading} className="ts-evidence ds-stack">
      <h2 id={heading} className="ds-heading">Evidence</h2>
      <div className="ds-stack" aria-live="polite" aria-atomic="true">
        {!evidence ? <p>No anchor for this sentence.</p> : <>
          <div>
            <strong>{suggestion ? 'Suggested passage' : 'Anchored passage'}</strong>
            <p>{evidence.node}</p>
          </div>
          <blockquote className="ts-quote">{evidence.quote}</blockquote>
          {evidence.standing && <p>Standing from yidam · {evidence.standing}</p>}
          {evidence.source && <div>
            <strong>Source</strong>
            <p>{evidence.source}</p>
            {evidence.passage && <blockquote>{evidence.passage}</blockquote>}
          </div>}
          {evidence.refusal && <div><strong>Needs an answer</strong><p>{evidence.refusal}</p></div>}
        </>}
      </div>
      {suggestion && onAccept && onDismiss && (
        <div className="ds-row ds-actions">
          <Button variant="ghost" onClick={() => onDismiss(evidence)}>Dismiss</Button>
          <Button onClick={() => onAccept(evidence)}>Accept</Button>
        </div>
      )}
    </Card>
  );
}
