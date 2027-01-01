export interface Evidence {
  kind: 'anchor' | 'suggestion';
  node: string;
  /** Exact words from the node. */
  quote: string;
  standing?: string;
  source?: string;
  passage?: string;
  refusal?: string;
}

export interface EvidencePanelProps {
  evidence: Evidence | null;
  onAccept?: (suggestion: Evidence) => void;
  onDismiss?: (suggestion: Evidence) => void;
}

export declare function EvidencePanel(props: EvidencePanelProps): JSX.Element;
