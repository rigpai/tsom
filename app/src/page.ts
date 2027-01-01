import type { Node } from 'prosemirror-model';
import type {
	Block,
	Change,
	Draft,
	ManuscriptDocument,
	Run,
	Sentence,
} from './engine.ts';
import { draftOf, inlineOf, schema } from './schema.ts';

// The engine keeps the file, and the page keeps the writer's words. Between them stand the blocks as the file has them:
// what the page shows is compared with those, and only the blocks that differ go back.

/** A block that the writer cannot edit. */
export interface Kept {
	/** Its place in the file. `null` when the file does not have it: it is new, or it has left the file. */
	place: number | null;
	block: Block;
}

/** A claim, from one word of its block to another. Words are counted by their letters, and spaces are not. */
interface Span {
	claim: number;
	/** Which sentence of the block it stands in. */
	sentence: number;
	from: number;
	to: number;
}

/** A block of the file, as the page showed it when the two last agreed. */
export interface Original {
	node: Node;
	line: number;
	spans: Span[];
}

export interface Page {
	doc: Node;
	originals: Original[];
	kept: Map<number, Kept>;
}

/** The page of a document that was just read. */
export function pageOf(document: ManuscriptDocument): Page {
	const kept = new Map<number, Kept>();
	const originals = document.blocks.map((block, place) => {
		const node = nodeOf(block, () => {
			kept.set(kept.size, { place, block });
			return kept.size - 1;
		});
		return { node, line: block.line, spans: spansOf(block) };
	});
	const nodes = originals.map(({ node }) => node);
	return {
		// A file with no words still needs a place to type.
		doc: schema.node(
			'doc',
			null,
			nodes.length === 0 ? [schema.node('paragraph')] : nodes,
		),
		originals,
		kept,
	};
}

const inline = (sentences: Sentence[]) =>
	inlineOf(sentences.flatMap(({ runs }) => runs));

function nodeOf({ content }: Block, keep: () => number): Node {
	switch (content.kind) {
		case 'heading':
			return schema.node(
				'heading',
				{ level: content.level },
				inline(content.sentences),
			);
		case 'paragraph':
			return schema.node('paragraph', null, inline(content.sentences));
		case 'quote':
			return schema.node(
				'quote',
				null,
				content.paragraphs.map((sentences) =>
					schema.node('paragraph', null, inline(sentences)),
				),
			);
		case 'rule':
			return schema.node('rule');
		case 'anchor':
		case 'footnote':
		case 'as_is':
			return schema.node('kept', { id: keep() });
	}
}

function spansOf({ content }: Block): Span[] {
	const sentences =
		content.kind === 'heading' || content.kind === 'paragraph'
			? content.sentences
			: content.kind === 'quote'
				? content.paragraphs.flat()
				: [];
	let at = 0;
	return sentences.flatMap((sentence, number) =>
		partsOf(sentence).flatMap(({ runs, claim }) => {
			const from = at;
			at += lettersIn(runs);
			return claim === null ? [] : [{ claim, sentence: number, from, to: at }];
		}),
	);
}

/** The words that one marker supports, back to the marker before it. */
interface Part {
	runs: Run[];
	claim: number | null;
}

export function partsOf(sentence: Sentence): Part[] {
	const parts: Part[] = [];
	let runs: Run[] = [];
	for (const run of sentence.runs) {
		const last = parts.at(-1);
		if (
			run.kind === 'marker' &&
			run.claim === null &&
			runs.length === 0 &&
			last
		) {
			// It stands beside the marker before it, and supports the same words.
			last.runs.push(run);
			continue;
		}
		runs.push(run);
		if (run.kind === 'marker' && run.claim !== null) {
			parts.push({ runs, claim: run.claim });
			runs = [];
		}
	}
	if (runs.length > 0) {
		parts.push({ runs, claim: null });
	}
	return parts;
}

/** The engine's own spaces. A space that does not break is a letter to it. */
const SPACE = /[ \t\n\r]/;

function lettersIn(runs: Run[]): number {
	return runs.reduce((count, run) => {
		switch (run.kind) {
			case 'words':
			case 'code':
				return count + Array.from(run.text.split(SPACE).join('')).length;
			case 'marker':
			case 'html':
				return count + 1;
			case 'break':
				return count;
		}
	}, 0);
}

/** Where each letter of a block starts and ends, from the start of the block. */
function lettersOf(block: Node): [number, number][] {
	const places: [number, number][] = [];
	block.descendants((node, at) => {
		if (node.isText) {
			let from = at + 1;
			for (const letter of node.text ?? '') {
				if (!SPACE.test(letter)) {
					places.push([from, from + letter.length]);
				}
				from += letter.length;
			}
		} else if (node.type.name === 'marker' || node.type.name === 'html') {
			places.push([at + 1, at + 2]);
		}
	});
	return places;
}

/** A claim of the document, where it stands on the page now. */
export interface PlacedClaim {
	claim: number;
	/** The same for the claims of one sentence. */
	sentence: string;
	from: number;
	to: number;
}

/** What the page marks, and no writer typed. */
export interface Places {
	claims: PlacedClaim[];
	/** The headings, by their lines in the file. */
	headings: { line: number; at: number }[];
}

/** Moves a place with the words around it. A positive `side` keeps it before what comes after it. */
type Move = (at: number, side: number) => number;

/**
 * Finds every claim and heading on the page. A block that is as the file has it says so itself, also after an undo. In
 * any other, they stand where the edits since `before` moved them.
 */
export function placesIn(
	doc: Node,
	originals: Original[],
	before: Places,
	move: Move,
): Places {
	const places: Places = { claims: [], headings: [] };
	const unused = new Map(
		originals.map((original) => [original.node, original]),
	);
	const found = new Set<number>();
	const lines = new Set<number>();
	doc.forEach((node, start) => {
		let original = unused.get(node);
		original ??= [...unused.values()].find((other) => other.node.eq(node));
		if (original === undefined) {
			return;
		}
		unused.delete(original.node);
		if (node.type === schema.nodes.heading) {
			places.headings.push({ line: original.line, at: start });
			lines.add(original.line);
		}
		const letters = original.spans.length === 0 ? [] : lettersOf(node);
		for (const { claim, sentence, from, to } of original.spans) {
			const [first, last] = [letters[from], letters[to - 1]];
			if (first !== undefined && last !== undefined) {
				places.claims.push({
					claim,
					sentence: `${original.line} ${sentence}`,
					from: start + first[0],
					to: start + last[1],
				});
				found.add(claim);
			}
		}
	});
	for (const claim of before.claims) {
		const from = move(claim.from, 1);
		const to = move(claim.to, -1);
		if (!found.has(claim.claim) && from < to) {
			places.claims.push({ ...claim, from, to });
		}
	}
	for (const { line, at } of before.headings) {
		const now = move(at, 1);
		if (!lines.has(line) && doc.nodeAt(now)?.type === schema.nodes.heading) {
			places.headings.push({ line, at: now });
		}
	}
	return places;
}

/** The blocks of the page that the file will have. One with no words is only a place to type. */
export function blocksOf(doc: Node): Node[] {
	return doc.children.filter(
		(node) =>
			node.type === schema.nodes.kept ||
			node.type === schema.nodes.rule ||
			lettersOf(node).length > 0,
	);
}

/** Whether a save would change the file. */
export function isChanged(doc: Node, originals: Original[]): boolean {
	const blocks = blocksOf(doc);
	return (
		blocks.length !== originals.length ||
		blocks.some((block, at) => !same(originals[at]?.node, block))
	);
}

/** What the writer changed, as the engine takes it. */
export function changesOf(
	doc: Node,
	originals: Original[],
	kept: Map<number, Kept>,
): Change[] {
	const keptOf = (id: number): Draft => {
		const { place = null, block } = kept.get(id) ?? {};
		if (place !== null) {
			return { kind: 'kept', block: place };
		}
		const content = block?.content;
		if (content?.kind === 'anchor' || content?.kind === 'footnote') {
			return content;
		}
		throw new Error('A part of this page is no longer in the file.');
	};
	return differences(
		originals.map(({ node }) => node),
		blocksOf(doc),
	).map(({ from, to, now }) => ({
		from,
		to,
		blocks: now.map((node) => draftOf(node, keptOf)),
	}));
}

/** Whether the page knows all of a block, so that the engine can write it where the file does not have it. */
const isWhole = ({ content }: Block): boolean =>
	content.kind === 'anchor' ||
	(content.kind === 'footnote' &&
		content.notes.every(({ kind }) => kind === 'anchor' || kind === 'answer'));

/** Whether a save could still put a block into the file. */
export const isKnown = (kept: Kept | undefined): boolean =>
	kept !== undefined && (kept.place !== null || isWhole(kept.block));

/** Whether an undo could not bring a block back, because only the file knew all of it. */
export function isLost(
	id: number,
	before: Map<number, Kept>,
	now: Map<number, Kept>,
): boolean {
	const was = before.get(id);
	if (was === undefined || was.place === null || isKnown(now.get(id))) {
		return false;
	}
	const { content } = was.block;
	// The same footnote with another answer still has its other notes.
	return !(
		content.kind === 'footnote' &&
		[...now.values()].some(
			({ place, block }) =>
				place !== null &&
				block.content.kind === 'footnote' &&
				block.content.label === content.label,
		)
	);
}

interface Difference {
	from: number;
	to: number;
	now: Node[];
}

/** More than this, and the blocks in between count as one difference. */
const MOST = 1_000_000;

const same = (a: Node | undefined, b: Node | undefined) =>
	a !== undefined && b !== undefined && (a === b || a.eq(b));

/** The ranges of `old` that differ, and what stands there now. It finds the longest list of blocks that stayed. */
function differences(old: Node[], now: Node[]): Difference[] {
	let start = 0;
	while (same(old[start], now[start])) {
		start += 1;
	}
	let [oldEnd, nowEnd] = [old.length, now.length];
	while (
		oldEnd > start &&
		nowEnd > start &&
		same(old[oldEnd - 1], now[nowEnd - 1])
	) {
		oldEnd -= 1;
		nowEnd -= 1;
	}
	const [rows, columns] = [oldEnd - start, nowEnd - start];
	if (rows === 0 && columns === 0) {
		return [];
	}
	if (rows * columns > MOST) {
		return [{ from: start, to: oldEnd, now: now.slice(start, nowEnd) }];
	}
	// How many blocks stay from each pair of places on.
	const stays = Array.from({ length: rows + 1 }, () =>
		Array.from({ length: columns + 1 }, () => 0),
	);
	const at = (row: number, column: number) => stays[row]?.[column] ?? 0;
	const isSame = (row: number, column: number) =>
		same(old[start + row], now[start + column]);
	for (let row = rows - 1; row >= 0; row -= 1) {
		for (let column = columns - 1; column >= 0; column -= 1) {
			(stays[row] as number[])[column] = isSame(row, column)
				? at(row + 1, column + 1) + 1
				: Math.max(at(row + 1, column), at(row, column + 1));
		}
	}
	const found: Difference[] = [];
	let [row, column] = [0, 0];
	while (row < rows || column < columns) {
		const [fromRow, fromColumn] = [row, column];
		while (
			(row < rows || column < columns) &&
			!(row < rows && column < columns && isSame(row, column))
		) {
			if (row < rows && at(row + 1, column) >= at(row, column + 1)) {
				row += 1;
			} else if (column < columns) {
				column += 1;
			} else {
				row += 1;
			}
		}
		found.push({
			from: start + fromRow,
			to: start + row,
			now: now.slice(start + fromColumn, start + column),
		});
		while (row < rows && column < columns && isSame(row, column)) {
			row += 1;
			column += 1;
		}
	}
	return found;
}

/**
 * The page after `doc` was saved, and the engine read the file again as `document`. The writer's page stays as it is. It
 * gives `null` when the two do not agree, and the page must then be read again.
 */
export function savedPage(
	doc: Node,
	document: ManuscriptDocument,
	kept: Map<number, Kept>,
): Omit<Page, 'doc'> | null {
	const nodes = blocksOf(doc);
	if (nodes.length !== document.blocks.length) {
		return null;
	}
	const next = new Map(
		[...kept].map(([id, { block }]) => [id, { place: null, block } as Kept]),
	);
	const originals: Original[] = [];
	for (const [place, block] of document.blocks.entries()) {
		const node = nodes[place] as Node;
		if (nodeOf(block, () => 0).type !== node.type) {
			return null;
		}
		if (node.type === schema.nodes.kept) {
			next.set(node.attrs['id'] as number, { place, block });
		}
		originals.push({ node, line: block.line, spans: spansOf(block) });
	}
	return { originals, kept: next };
}
