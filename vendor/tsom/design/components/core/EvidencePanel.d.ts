import { ReactNode } from 'react';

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
  children?: never;
  evidence: Evidence | null;
  onAccept?: (suggestion: Evidence) => void;
  onDismiss?: (suggestion: Evidence) => void;
}

export interface ComposedEvidencePanelProps {
  children: ReactNode;
  evidence?: never;
  onAccept?: never;
  onDismiss?: never;
}

export declare function EvidencePanel(props: EvidencePanelProps | ComposedEvidencePanelProps): JSX.Element;
