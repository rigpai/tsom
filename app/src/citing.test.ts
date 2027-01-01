import { EditorState, TextSelection } from 'prosemirror-state';
import { describe, expect, it } from 'vitest';
import { wholeWords } from './Citing.tsx';
import {
	aim,
	answered,
	below,
	freshLabel,
	sentenceStarts,
	wordsIn,
} from './citing.ts';
import type { Content, Note } from './engine.ts';
import { pageOf } from './page.ts';
import { recorded } from './recorded.ts';
import { schema } from './schema.ts';

const text = (words: string, ...marks: string[]) =>
	schema.text(
		words,
		marks.map((mark) => schema.mark(mark)),
	);
const marker = (label: string) => schema.node('marker', { label });
const paragraph = (...inline: ReturnType<typeof text>[]) =>
	schema.node('paragraph', null, inline);

const sentences = (
	prose: string,
	isCode: (at: number) => boolean = () => false,
) => {
	const starts = [0, ...sentenceStarts(prose, isCode)];
	return starts.map((start, at) => prose.slice(start, starts[at + 1]).trim());
};

const kept = (id: number) => schema.node('kept', { id });

const isFootnote = (id: number) => id < 2;

const footnote = (label: string, ...notes: Note[]): Content => ({
	kind: 'footnote',
	label,
	notes,
});

const anchor = (line: number, node: string): Note => ({
	kind: 'anchor',
	line,
	node,
	tag: null,
	span: 'S.',
});

const answer = (line: number, node: string, refusal: string, words: string) =>
	({ kind: 'answer', line, node, refusal, answer: words }) as const;

describe('a sentence', () => {
	it('ends where the engine says that it does', () => {
		let count = 0;
		for (const document of Object.values(recorded.documents)) {
			const { doc } = pageOf(document);
			const blocks = document.blocks.map(({ content }) => content);
			for (const [at, content] of blocks.entries()) {
				if (content.kind !== 'paragraph') {
					continue;
				}
				const block = doc.child(at);
				let start = 0;
				doc.forEach((_, offset, index) => {
					start = index === at ? offset : start;
				});
				for (const sentence of content.sentences) {
					const words = sentence.runs
						.map((run) => ('text' in run ? run.text : ''))
						.join('')
						.trim();
					const place = start + 1 + offsetOf(block, words);
					const state = EditorState.create({
						doc,
						selection: TextSelection.create(doc, place),
					});
					const target = aim(state);
					expect(target && wordsIn(doc, target)).toBe(words);
					count += 1;
				}
			}
		}
		expect(count).toBeGreaterThan(10);
	});

	it('does not end at an initial, before a small letter, or in code', () => {
		expect(
			sentences('J. Doe left. He came at 5 p.m. and sat. “So?” Yes!'),
		).toEqual(['J. Doe left.', 'He came at 5 p.m. and sat.', '“So?”', 'Yes!']);
		expect(sentences('Élan é. Vu. 1968 was dry… Ça va.')).toEqual([
			'Élan é. Vu.',
			'1968 was dry…',
			'Ça va.',
		]);
		expect(sentences('He ran approx. ten miles.')).toHaveLength(1);
		expect(sentences('Run ab. B now.')).toHaveLength(2);
		expect(sentences('Run ab. B now.', (at) => at < 9)).toHaveLength(1);
	});
});

/** Where the first word of a sentence is in a block. */
function offsetOf(block: ReturnType<typeof paragraph>, words: string): number {
	let found = -1;
	const first = words.slice(0, 8);
	block.forEach((node, offset) => {
		const at = node.text?.indexOf(first) ?? -1;
		if (found < 0 && at >= 0) {
			found = offset + at;
		}
	});
	return found < 0 ? 0 : found + 1;
}

describe('the words to cite', () => {
	const doc = schema.node('doc', null, [
		paragraph(
			text('It '),
			text('fell.', 'strong'),
			marker('a'),
			marker('b'),
			text(' Then it rose. '),
		),
		paragraph(text('Next'), schema.node('break'), text('one.')),
		paragraph(),
		paragraph(text('  ')),
		schema.node('kept', { id: 0 }),
	]);
	const at = (from: number, to = from) => {
		const selection = TextSelection.create(doc, from, to);
		const target = aim(EditorState.create({ doc, selection }));
		return target && [wordsIn(doc, target), target.to];
	};

	it('are the sentence that the writer is in', () => {
		for (const place of [1, 5, 9, 10, 11]) {
			expect(at(place)).toEqual(['It fell.', 11]);
		}
		for (const place of [12, 18, 26]) {
			expect(at(place)).toEqual(['Then it rose.', 25]);
		}
		expect(at(29)).toEqual(['Next one.', 37]);
	});

	it('are what the writer selected', () => {
		expect(at(12, 20)).toEqual(['Then it', 19]);
		expect(at(1, 9)).toEqual(['It fell.', 11]);
	});

	it('can start after a line break, and end in bold', () => {
		const lines = schema.node('doc', null, [
			paragraph(
				text('One two.'),
				schema.node('break'),
				text('Three '),
				text('four.', 'strong'),
			),
		]);
		const selection = TextSelection.create(lines, 12);
		const target = aim(EditorState.create({ doc: lines, selection }));
		expect(target && wordsIn(lines, target)).toBe('Three four.');
	});

	it('are none where there is no sentence', () => {
		// Two blocks, one with no words, and one with a space.
		expect(at(3, 30)).toBeNull();
		expect(at(39)).toBeNull();
		expect(at(41)).toBeNull();
		expect(at(11, 12)).toBeNull();
	});
});

it('a new footnote stands below those that the block has', () => {
	const words = paragraph(text('A.'));
	const doc = schema.node('doc', null, [
		schema.node('quote', null, [words, words]),
		kept(0),
		kept(1),
		kept(2),
		words,
	]);
	expect(below(doc, 3, isFootnote)).toBe(12);
	expect(below(doc, 15, isFootnote)).toBe(17);
});

describe('a label', () => {
	it('is the name of the node, with a number when that is taken', () => {
		const doc = schema.node('doc', null, [
			paragraph(text('A.'), marker('Dam')),
		]);
		const empty = schema.node('doc', null, [paragraph()]);
		expect(freshLabel('gage/dam', empty, [])).toBe('dam');
		expect(freshLabel('gage/dam', doc, [])).toBe('dam-2');
		expect(freshLabel('gage/dam', doc, [footnote('dam-2')])).toBe('dam-3');
		const list: Content = { kind: 'as_is', what: 'list', text: '- x[^DAM]' };
		expect(freshLabel('gage/dam', empty, [list])).toBe('dam-2');
		const note: Note = { kind: 'as_is', text: '- x[^dam]' };
		expect(freshLabel('gage/dam', empty, [footnote('x', note)])).toBe('dam-2');
	});
	it('holds only what every Markdown reader takes', () => {
		const empty = schema.node('doc', null, [paragraph()]);
		expect(freshLabel('a/b.c]é d', empty, [])).toBe('b-c-d');
		expect(freshLabel('a/é', empty, [])).toBe('node');
	});
});

describe('an answer', () => {
	const notes = [
		anchor(3, 'a/b'),
		answer(6, 'a/b', 'Not\nwhy.', 'Old.'),
		anchor(10, 'c/d'),
	];
	const give = (line: number, node: string, refusal: string) =>
		answered(
			notes,
			{ line, label: 'n' },
			{ node, refusal, answer: ' New\n words. ' },
		);

	it('goes below its anchor, after the answers that are there', () => {
		const added = answer(0, 'a/b', 'Not when.', 'New words.');
		expect(give(3, 'a/b', 'Not when.')).toEqual([
			notes[0],
			notes[1],
			added,
			notes[2],
		]);
		const last = answer(0, 'c/d', 'Not when.', 'New words.');
		expect(give(10, 'c/d', 'Not when.')).toEqual([...notes, last]);
		// A new anchor has no line yet.
		expect(give(0, 'c/d', 'Not when.')).toEqual([...notes, last]);
	});

	it('takes the place of an earlier one, and the node keeps its words', () => {
		const changed = answer(6, 'a/b', 'Not\nwhy.', 'New words.');
		const want = [notes[0], changed, notes[2]];
		expect(give(6, 'a/b', 'Not why.')).toEqual(want);
		expect(give(3, 'a/b', 'Not why.')).toEqual(want);
	});

	it('needs its anchor', () => {
		expect(give(4, 'a/b', 'Not why.')).toBeNull();
		expect(give(0, 'e/f', 'Not why.')).toBeNull();
	});
});

it('fewer words are still the words of the node', () => {
	const span = 'One **two**\n  three, four.';
	// What the field shows is "One **two** three, four."
	expect(wholeWords(span, 6, 14)).toBe('**two**\n  three,');
	expect(wholeWords(span, 4, 12)).toBe('**two**');
	expect(wholeWords(span, 0, 3)).toBe('One');
	expect(wholeWords(span, 18, 99)).toBe('three, four.'.slice(7));
	expect(wholeWords(span, 5, 5)).toBe(span);
	expect(wholeWords(span, 3, 4)).toBe(span);
});
