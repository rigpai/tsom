import { invoke } from '@tauri-apps/api/core';

// These types are the engine's answers, as `crates/tsom-core` writes them. `app/example/recorded/engine.json` holds one
// of each, and a test in `crates/tsom` holds that file to the engine.

export type Reach = 'internal' | 'attributed' | 'public';

export interface ListedFile {
	file: string;
	title: string;
}

export interface Project {
	root: string;
	name: string;
	works: { name: string; files: ListedFile[] }[];
}

export interface Anchor {
	line: number;
	node: string;
	tag: string | null;
	span: string;
}

export interface Answer {
	line: number;
	node: string;
	refusal: string;
	answer: string;
}

export interface Claim {
	line: number;
	text: string;
	label: string | null;
	anchors: Anchor[];
	answers: Answer[];
	reach: Reach;
	broken: boolean;
}

export type Mark =
	| { kind: 'strong' | 'emphasis' | 'strikethrough' }
	| { kind: 'link'; href: string; title: string };

export type Run =
	| { kind: 'words' | 'code'; text: string; marks: Mark[] }
	| {
			kind: 'marker';
			label: string;
			is_defined: boolean;
			/** The claim that it makes, by its place in the document's claims. */
			claim: number | null;
	  }
	| { kind: 'break' }
	| { kind: 'html'; text: string };

export interface Sentence {
	line: number;
	claims: number[];
	runs: Run[];
}

export type Note =
	| ({ kind: 'anchor' } & Anchor)
	| ({ kind: 'answer' } & Answer)
	| { kind: 'paragraph'; sentences: Sentence[] }
	| { kind: 'as_is'; text: string };

export type Content =
	| { kind: 'heading'; level: number; sentences: Sentence[] }
	| { kind: 'paragraph'; sentences: Sentence[] }
	| { kind: 'quote'; paragraphs: Sentence[][] }
	| { kind: 'rule' }
	| ({ kind: 'anchor' } & Anchor)
	| { kind: 'footnote'; label: string; notes: Note[] }
	| { kind: 'as_is'; what: string; text: string };

export interface Block {
	start: number;
	end: number;
	line: number;
	/** The claims that stand here, by their place in the document's claims. */
	claims: number[];
	content: Content;
}

export interface ManuscriptDocument {
	/** Tells this text of the file from any other. */
	version: string;
	/** Why the writer cannot edit the file, or `null` when they can. */
	locked: string | null;
	file: string;
	blocks: Block[];
	claims: Claim[];
}

/** A run of a changed block. The engine finds out what a marker marks. */
export type DraftRun =
	Exclude<Run, { kind: 'marker' }> | { kind: 'marker'; label: string };

/** A block as the page has it now. */
export type Draft =
	| { kind: 'heading'; level: number; runs: DraftRun[] }
	| { kind: 'paragraph'; runs: DraftRun[] }
	| { kind: 'quote'; paragraphs: DraftRun[][] }
	| { kind: 'rule' }
	/** A block of the file as it was, by its place in the document's blocks. */
	| { kind: 'kept'; block: number };

/** Some blocks of the document, side by side, and what stands there now. */
export interface Change {
	from: number;
	to: number;
	blocks: Draft[];
}

export interface Finding {
	file: string;
	line: number;
	finder: 'tsom' | 'yidam';
	check: string;
	severity: string;
	node: string | null;
	message: string;
}

export interface Verdict {
	file: string;
	claim: number;
	line: number;
	reach: Reach;
	tier: string | null;
	standings: (string | null)[];
	failed: boolean;
	findings: Finding[];
	destinations: { destination: string; reach: Reach; admits: boolean | null }[];
}

export interface CheckReport {
	files: number;
	claims: number;
	failing: number;
	lacking: number;
	findings: Finding[];
	verdicts: Verdict[];
	yidam: string;
	notes: string;
}

export interface Evidence {
	node: string;
	label: string | null;
	passage: string | null;
	sources: string[];
}

/** What the page can ask. Each refusal is a sentence for the writer. */
export interface Engine {
	/** `null` when the writer chooses none. */
	chooseFolder(): Promise<string | null>;
	openProject(folder: string): Promise<Project>;
	readDocument(root: string, file: string): Promise<ManuscriptDocument>;
	check(root: string): Promise<CheckReport>;
	evidence(root: string, node: string, span: string): Promise<Evidence>;
	/** Writes the changes that were made to this version of the file, and gives the document that the file is now. */
	save(
		root: string,
		file: string,
		version: string,
		changes: Change[],
	): Promise<ManuscriptDocument>;
	/** While the page holds changes that no file has, closing the window asks first. */
	holdWindow(isHeld: boolean): Promise<void>;
}

/** The engine in the app. */
export const tauriEngine: Engine = {
	chooseFolder: () => invoke('choose_folder'),
	openProject: (folder) => invoke('open_project', { folder }),
	readDocument: (root, file) => invoke('read_document', { root, file }),
	check: (root) => invoke('check', { root }),
	evidence: (root, node, span) => invoke('evidence', { root, node, span }),
	save: (root, file, version, changes) =>
		invoke('save', { root, file, version, changes }),
	holdWindow: (isHeld) => invoke('hold_window', { isHeld }),
};
