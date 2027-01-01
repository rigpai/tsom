import type { Node } from 'prosemirror-model';
import {
	type EditorState,
	Plugin,
	PluginKey,
	type Transaction,
} from 'prosemirror-state';
import { Decoration, DecorationSet } from 'prosemirror-view';
import type { Anchor, Answer, Content, Note } from './engine.ts';
import { schema } from './schema.ts';

// Where a new anchor goes, and what it changes on the page. The engine writes it into the file, at a save.

/** The words that the writer wants to cite. The marker goes at `to`. */
export interface Target {
	from: number;
	to: number;
}

const key = new PluginKey<Target | null>('citing');

/** Keeps the words in sight while the writer looks for a node, and moves them with what is typed around them. */
export const citingPlugin = () =>
	new Plugin<Target | null>({
		key,
		state: {
			init: () => null,
			apply: (tr, target) => {
				const news = tr.getMeta(key) as { target: Target | null } | undefined;
				if (news !== undefined) {
					return news.target;
				}
				if (target === null || !tr.docChanged) {
					return target;
				}
				const from = tr.mapping.map(target.from, 1);
				const to = tr.mapping.map(target.to, -1);
				return from < to ? { from, to } : null;
			},
		},
		props: {
			decorations: (state) => {
				const target = key.getState(state);
				return target
					? DecorationSet.create(state.doc, [
							Decoration.inline(target.from, target.to, {
								class: 'app-citing',
							}),
						])
					: null;
			},
		},
	});

export const targetOf = (state: EditorState): Target | null =>
	key.getState(state) ?? null;

export const aimAt = (tr: Transaction, target: Target | null): Transaction =>
	tr.setMeta(key, { target });

const CLOSERS = /^["'”’)\]»]+/;
const SPACE = /^\s+/;

/**
 * Where each sentence of `prose` starts, after the first. It is `sentence_starts` of `crates/tsom-core`, which says which
 * sentence a marker supports. A test holds the two to one answer.
 */
export function sentenceStarts(
	prose: string,
	isCode: (at: number) => boolean,
): number[] {
	const starts: number[] = [];
	for (const stop of prose.matchAll(/[.?!…]/g)) {
		const after = prose.slice(stop.index + 1).replace(CLOSERS, '');
		const next = after.replace(SPACE, '');
		const word = /[\p{L}\p{N}]*$/u.exec(prose.slice(0, stop.index))?.[0] ?? '';
		const isInitial = stop[0] === '.' && /^\p{L}$/u.test(word);
		if (
			next !== '' &&
			next.length < after.length &&
			!/^\p{Ll}/u.test(next) &&
			!isInitial &&
			!isCode(stop.index)
		) {
			starts.push(prose.length - next.length);
		}
	}
	return starts;
}

/** The words of a block, and where each letter of them is on the page. A marker has no words. */
function proseOf(block: Node, start: number) {
	let prose = '';
	const places: number[] = [];
	const code = new Set<number>();
	block.forEach((node, offset) => {
		const text =
			node.type === schema.nodes.break ? ' ' : node.isText ? node.text : '';
		for (let at = 0; at < (text ?? '').length; at += 1) {
			if (schema.marks.code.isInSet(node.marks)) {
				code.add(places.length);
			}
			places.push(start + offset + at);
		}
		prose += text ?? '';
	});
	return { prose, places, code };
}

/** The words that Cite is about: those that the writer selected, or else the sentence that they are in. */
export function aim(state: EditorState): Target | null {
	const { $from, $to, empty } = state.selection;
	const block = $from.parent;
	if (!block.isTextblock || !$from.sameParent($to)) {
		return null;
	}
	const { prose, places, code } = proseOf(block, $from.start());
	// How many letters stand before a place.
	const before = (at: number) => places.filter((place) => place < at).length;
	let [first, end] = [before($from.pos), before($to.pos)];
	if (empty) {
		const starts = sentenceStarts(prose, (at) => code.has(at));
		const at = starts.filter((start) => start <= first).length;
		end = starts[at] ?? prose.length;
		first = starts[at - 1] ?? 0;
	}
	const words = prose.slice(first, end);
	const from = places[first + words.length - words.trimStart().length];
	const last = places[first + words.trimEnd().length - 1];
	if (words.trim() === '' || from === undefined || last === undefined) {
		return null;
	}
	// Beside another marker, it supports the same words.
	let to = last + 1;
	while (state.doc.nodeAt(to)?.type === schema.nodes.marker) {
		to += 1;
	}
	return { from, to };
}

export const wordsIn = (doc: Node, { from, to }: Target) =>
	doc.textBetween(from, to, ' ', ({ type }) =>
		type === schema.nodes.break ? ' ' : '',
	);

/** A label that no footnote or marker of the page has. It is the node's name, so a person can read the file. */
export function freshLabel(
	node: string,
	doc: Node,
	contents: Content[],
): string {
	const taken = new Set<string>();
	doc.descendants(({ type, attrs }) => {
		if (type === schema.nodes.marker) {
			taken.add(String(attrs['label']).toLowerCase());
		}
	});
	const hidden: string[] = [];
	for (const content of contents) {
		if (content.kind === 'footnote') {
			taken.add(content.label.toLowerCase());
			for (const note of content.notes) {
				hidden.push(JSON.stringify(note).toLowerCase());
			}
		} else if (content.kind === 'as_is') {
			hidden.push(content.text.toLowerCase());
		}
	}
	const name =
		node
			.slice(node.indexOf('/') + 1)
			.replaceAll(/[^A-Za-z0-9_-]+/g, '-')
			.replaceAll(/^-+|-+$/g, '') || 'node';
	for (let number = 1; ; number += 1) {
		const label = number === 1 ? name : `${name}-${number}`;
		const low = label.toLowerCase();
		if (!taken.has(low) && !hidden.some((text) => text.includes(`[^${low}]`))) {
			return label;
		}
	}
}

/** One anchor or answer on the page. One that the file has is known by its line, and a new one by its footnote. */
export interface Place {
	line: number;
	label: string | null;
}

export const isAt = (content: Content, { line, label }: Place): boolean =>
	content.kind === 'footnote' &&
	(line > 0
		? content.notes.some((note) => 'line' in note && note.line === line)
		: content.label === label);

/** The words on one line, as the engine compares them. */
export const flat = (words: string) => words.trim().split(/\s+/).join(' ');

/** The notes of a footnote once the writer has answered a refusal. `null` when the anchor is no longer there. */
export function answered(
	notes: Note[],
	place: Place,
	{ node, refusal, answer }: Omit<Answer, 'line'>,
): Note[] | null {
	const next = [...notes];
	const isSame = (note: Note | undefined) =>
		note?.kind === 'answer' && flat(note.refusal) === flat(refusal);
	const first = notes.findIndex((note) =>
		place.line > 0
			? 'line' in note && note.line === place.line
			: note.kind === 'anchor' && note.node === node,
	);
	const found = notes[first];
	if (found === undefined) {
		return null;
	}
	let at = first;
	if (found.kind === 'anchor') {
		// The answers of an anchor stand below it.
		at += 1;
		while (notes[at]?.kind === 'answer' && !isSame(notes[at])) {
			at += 1;
		}
	}
	const old = notes[at];
	const isOld = old?.kind === 'answer' && (at === first || isSame(old));
	next.splice(at, isOld ? 1 : 0, {
		kind: 'answer',
		line: isOld ? old.line : 0,
		node,
		refusal: isOld ? old.refusal : refusal,
		answer: flat(answer),
	});
	return next;
}

/** An anchor that the writer chose. It has no tag, because a tag states a standing, and yidam gives that. */
export const newAnchor = (node: string, span: string): Anchor => ({
	line: 0,
	node,
	tag: null,
	span,
});

/** The place after a block, and after the footnotes below it. */
export function below(
	doc: Node,
	at: number,
	isFootnote: (id: number) => boolean,
) {
	let index = doc.resolve(at).index(0);
	let end = doc.resolve(at).after(1);
	for (;;) {
		index += 1;
		const next = doc.maybeChild(index);
		if (
			next?.type !== schema.nodes.kept ||
			!isFootnote(next.attrs['id'] as number)
		) {
			return end;
		}
		end += next.nodeSize;
	}
}
