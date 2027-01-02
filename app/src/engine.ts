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
	/** An anchor or a footnote that the file does not have so. The engine keeps the notes that it has. */
	| Extract<Content, { kind: 'anchor' | 'footnote' }>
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
	/** What the node says that the passage does not establish. */
	refusals: string[];
}

/** What yidam found, the best first. */
export interface Search {
	hits: { node: string; label: string; snippet: string }[];
	/** Why it found nothing. */
	absence: string | null;
	/** Whether it compared words and not meanings. */
	by_words: boolean;
}

/** One paragraph of a node, in pieces that the writer can pick. */
export interface Passage {
	key: string;
	pieces: { text: string; is_sentence: boolean }[];
	refusals: string[];
}

export interface NodeText {
	node: string;
	label: string | null;
	passages: Passage[];
}

/** How suggestions stand in one project. The page learns whether there is a key, and never sees one. */
export interface Setup {
	notice: {
		says: string[];
		links: { text: string; address: string }[];
	};
	/** Whether the writer agreed to this notice for this project. */
	is_agreed: boolean;
	/** Whether `tsom.toml` turns suggestions off for everyone. */
	is_off: boolean;
	/** Why no sentence of the open document can be sent. */
	stopped: string | null;
	has_key: boolean;
	/** Where the key is kept. */
	place: string;
}

/** What a model suggests for one sentence. */
export interface Suggestions {
	/** The strongest first. Empty when the model found no support. */
	passages: Suggested[];
	/** How many of the nodes that yidam found the model chose from. With none, no model was asked. */
	offered: number;
	/** The nodes that the model read. */
	read: string[];
	/** The nodes that are too long to read whole. */
	read_in_part: string[];
	/** The nodes that were not sent because they are private. */
	withheld: string[];
}

/** Words of a node that the model points to, by their place in its passages. */
export interface Suggested {
	node: string;
	label: string | null;
	passage: number;
	from: number;
	to: number;
	span: string;
	/** The model's words, and not the corpus's. */
	reason: string;
}

/** What the page can ask. Each refusal is a sentence for the writer. */
/** What came of a check of the wording. */
export type Checked =
	| { kind: 'answer'; warning: Warning | null; read: string[] }
	/** The nodes are long, and nothing was sent. It is sent when the writer agrees to this many cents. */
	| { kind: 'costs'; cents: number };

/** A model's opinion of a sentence, and no verdict. */
export interface Warning {
	/** The words of the sentence that go too far. */
	words: string[];
	reason: string;
	softer: string | null;
}

/** A node that a sentence cites, and the words that it quotes from it. */
export type Cited = Pick<Anchor, 'node' | 'span'>;

export interface Engine {
	/** `null` when the writer chooses none. */
	chooseFolder(): Promise<string | null>;
	openProject(folder: string): Promise<Project>;
	readDocument(root: string, file: string): Promise<ManuscriptDocument>;
	check(root: string): Promise<CheckReport>;
	evidence(root: string, node: string, span: string): Promise<Evidence>;
	/** Searches the corpus. */
	search(root: string, query: string): Promise<Search>;
	readNode(root: string, node: string): Promise<NodeText>;
	/** Writes the changes that were made to this version of the file, and gives the document that the file is now. */
	save(
		root: string,
		file: string,
		version: string,
		changes: Change[],
	): Promise<ManuscriptDocument>;
	suggestions(root: string, file: string | null): Promise<Setup>;
	/** Keeps the writer's answer to the notice, for this project. */
	agree(root: string, isAgreed: boolean): Promise<void>;
	/** Gives the key to the system's store. Nothing gives it back. */
	keepKey(key: string): Promise<void>;
	takeKeyAway(): Promise<void>;
	/** Asks the provider whether the key works. It sends nothing of the project. */
	testKey(): Promise<void>;
	/** Sends the sentence, and passages of the corpus. The engine sends nothing without the writer's consent and key. */
	suggest(root: string, file: string, sentence: string): Promise<Suggestions>;
	/** Sends the sentence, and the whole of each cited node. `cents` is what the writer has agreed to for long ones. */
	checkWording(
		root: string,
		file: string,
		sentence: string,
		cited: Cited[],
		cents: number | null,
	): Promise<Checked>;
	/** Opens a link of the notice in the writer's own browser, by its place there. */
	openLink(at: number): Promise<void>;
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
	search: (root, query) => invoke('search', { root, query }),
	readNode: (root, node) => invoke('read_node', { root, node }),
	save: (root, file, version, changes) =>
		invoke('save', { root, file, version, changes }),
	suggestions: (root, file) => invoke('suggestions', { root, file }),
	agree: (root, isAgreed) => invoke('agree', { root, isAgreed }),
	keepKey: (key) => invoke('keep_key', { key }),
	takeKeyAway: () => invoke('take_key_away'),
	testKey: () => invoke('test_key'),
	suggest: (root, file, sentence) =>
		invoke('suggest', { root, file, sentence }),
	checkWording: (root, file, sentence, cited, cents) =>
		invoke('check_wording', { root, file, sentence, cited, cents }),
	openLink: (at) => invoke('open_link', { at }),
	holdWindow: (isHeld) => invoke('hold_window', { isHeld }),
};
