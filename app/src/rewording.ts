import type { Node } from 'prosemirror-model';
import type { EditorState } from 'prosemirror-state';
import { flat, type Target } from './citing.ts';
import { claimsOf } from './claims.ts';
import { schema } from './schema.ts';

// A softer sentence takes the place of the writer's own here. Only the words that differ change, so the footnotes, links
// and emphasis around them stay as they were.

/** The words that the footnote in hand supports, where they stand on the page. */
export interface Passage extends Target {
	/** The claims of the sentence up to the one in hand, by their place in the document's claims. */
	claims: number[];
}

/** `null` when no claim is in hand, and when it stands in a block that the writer cannot edit. */
export function passageInHand(state: EditorState): Passage | null {
	const { places, selected } = claimsOf(state);
	const last = places.claims.find(({ claim }) => claim === selected);
	if (last === undefined) {
		return null;
	}
	// A later footnote supports all the words before it in the sentence.
	const parts = places.claims.filter(
		({ sentence, from }) => sentence === last.sentence && from <= last.from,
	);
	parts.sort((one, other) => one.from - other.from);
	return {
		from: Math.min(...parts.map(({ from }) => from)),
		to: last.to,
		claims: parts.map(({ claim }) => claim),
	};
}

/** Some words of the page, and what takes their place. */
export interface Edit extends Target {
	words: string;
}

/**
 * What makes the words at `passage` into `softer`. The last edit on the page comes first, so that the places of the
 * others stay right when they are made in turn. `null` when a footnote, a link or emphasis stands among the words that
 * differ, because nobody has said where it goes then.
 */
export function editsFor(
	doc: Node,
	passage: Target,
	softer: string,
): Edit[] | null {
	const old = wordsOf(doc, passage);
	const next = flat(softer).split(' ');
	if (old.length === 0 || flat(softer) === '') {
		return null;
	}
	const edits: Edit[] = [];
	for (const { from, to, first, end } of differing(
		old.map(({ text }) => text),
		next,
	)) {
		const words = next.slice(first, end).join(' ');
		const edit = editOf(old, from, to, words);
		const before = old[from - 1]?.to ?? edit.from;
		// New words between two others go on neither side of a footnote by a guess.
		const start = from === to ? Math.min(before, edit.from) : edit.from;
		if (!isPlain(doc, start, edit.to)) {
			return null;
		}
		edits.unshift(edit);
	}
	return edits.length === 0 ? null : edits;
}

/** One edit, for the words from `from` to `to`. There are none of them when words are only added. */
function editOf(old: Word[], from: number, to: number, words: string): Edit {
	const [first, last, after, before] = [
		old[from],
		old[to - 1],
		old[to],
		old[from - 1],
	];
	if (from === to) {
		// Words that come first are still the sentence's own when they take the place of its first word.
		return first === undefined
			? { from: before?.to ?? 0, to: before?.to ?? 0, words: ` ${words}` }
			: { from: first.from, to: first.to, words: `${words} ${first.text}` };
	}
	if (words !== '') {
		return { from: first?.from ?? 0, to: last?.to ?? 0, words };
	}
	// A space goes with words that are taken out.
	return after === undefined
		? { from: before?.to ?? 0, to: last?.to ?? 0, words }
		: { from: first?.from ?? 0, to: after.from, words };
}

interface Word extends Target {
	text: string;
}

/** The words at `passage`. A marker is in none, so a word can have one in its middle. */
function wordsOf(doc: Node, { from, to }: Target): Word[] {
	const words: Word[] = [];
	let word: Word | null = null;
	doc.nodesBetween(from, to, (node, at) => {
		if (node.type === schema.nodes.break) {
			word = null;
		}
		for (let index = 0; index < (node.text ?? '').length; index += 1) {
			const place = at + index;
			const letter = node.text?.[index] ?? '';
			if (place < from || place >= to) {
				continue;
			}
			if (/\s/.test(letter)) {
				word = null;
			} else if (word === null) {
				word = { from: place, to: place + 1, text: letter };
				words.push(word);
			} else {
				word.text += letter;
				word.to = place + 1;
			}
		}
	});
	return words;
}

/** Whether nothing but words without marks stands there. */
function isPlain(doc: Node, from: number, to: number): boolean {
	let isBare = true;
	// Words that are added at one place take their look from the word before them.
	doc.nodesBetween(from === to ? from - 1 : from, to, (node) => {
		if (node.isInline && !(node.isText && node.marks.length === 0)) {
			isBare = false;
		}
	});
	return isBare;
}

/** A stretch of the old words, and the stretch of the new ones that takes its place. */
interface Stretch {
	from: number;
	to: number;
	first: number;
	end: number;
}

/** Where two lists of words differ, with as many words as can be left alone. */
function differing(old: string[], next: string[]): Stretch[] {
	// How many words the two share from each place on.
	const shared = Array.from({ length: old.length + 1 }, () =>
		Array.from({ length: next.length + 1 }, () => 0),
	);
	const at = (row: number, column: number) => shared[row]?.[column] ?? 0;
	for (let row = old.length - 1; row >= 0; row -= 1) {
		for (let column = next.length - 1; column >= 0; column -= 1) {
			(shared[row] as number[])[column] =
				old[row] === next[column]
					? at(row + 1, column + 1) + 1
					: Math.max(at(row + 1, column), at(row, column + 1));
		}
	}
	const stretches: Stretch[] = [];
	let [row, column] = [0, 0];
	while (row < old.length || column < next.length) {
		const [from, first] = [row, column];
		while (
			(row < old.length || column < next.length) &&
			!(row < old.length && column < next.length && old[row] === next[column])
		) {
			if (row < old.length && at(row + 1, column) >= at(row, column + 1)) {
				row += 1;
			} else if (column < next.length) {
				column += 1;
			} else {
				row += 1;
			}
		}
		if (from < row || first < column) {
			stretches.push({ from, to: row, first, end: column });
		}
		while (
			row < old.length &&
			column < next.length &&
			old[row] === next[column]
		) {
			row += 1;
			column += 1;
		}
	}
	return stretches;
}
