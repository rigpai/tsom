import { type Node, Slice } from 'prosemirror-model';
import { EditorState } from 'prosemirror-state';
import { describe, expect, it } from 'vitest';
import { flat, wordsIn } from './citing.ts';
import { editsFor } from './rewording.ts';
import { schema } from './schema.ts';

const text = (words: string, ...marks: ('strong' | 'emphasis' | 'code')[]) =>
	schema.text(
		words,
		marks.map((mark) => schema.mark(mark)),
	);
const marker = (label: string) => schema.node('marker', { label });
const line = () => schema.node('break');
const page = (...inline: Node[]) =>
	schema.node('doc', null, [schema.node('paragraph', null, inline)]);

/** The page after the change, from the start of the paragraph to the last marker. `null` when the app refuses it. */
function reworded(doc: Node, softer: string) {
	const passage = { from: 1, to: doc.content.size - 1 };
	const edits = editsFor(doc, passage, softer);
	if (edits === null) {
		return null;
	}
	const { tr } = EditorState.create({ doc });
	for (const { from, to, words } of edits) {
		tr.replace(
			from,
			to,
			words === ''
				? Slice.empty
				: new Slice(
						schema.nodes.paragraph.create(null, text(words)).content,
						0,
						0,
					),
		);
	}
	return tr.doc;
}

const WORDS = 'The river fell by a third and will fall again.';

describe('a softer sentence', () => {
	it.each([
		'The river fell by a third and may fall again.',
		'The river fell by a third.',
		'It fell by a third and will fall again.',
		'In August the river fell by a third and will fall again.',
		'The river fell by about a third and will fall again.',
		'The river fell by a third and will fall again, perhaps.',
		'The river fell by a third and will fall again. So they say.',
		'fell by a third and will fall again.',
		'The river fell and will fall again.',
		'The river fell by a third and will',
		'The The river fell by a a third and and will fall again. again.',
		'again. fall will and third a by fell river The',
		'Nobody knows.',
	])('comes out as “%s”', (softer) => {
		const doc = reworded(page(text(WORDS), marker('a')), softer);
		expect(doc).not.toBeNull();
		const now = doc as Node;
		const end = now.content.size - 1;
		expect(flat(wordsIn(now, { from: 1, to: end }))).toBe(softer);
		// It leaves no stray space, and its footnote still ends it.
		expect(wordsIn(now, { from: 1, to: end })).toBe(softer);
		expect(now.firstChild?.lastChild?.type.name).toBe('marker');
	});

	it('leaves every footnote, link and emphasis that it does not touch', () => {
		const link = schema.text('station', [
			schema.mark('link', { href: 'https://example.com' }),
		]);
		const doc = page(
			text('The '),
			text('lower', 'emphasis'),
			text(' river fell,'),
			marker('a'),
			text(' as the '),
			link,
			text(' says, and it will fall'),
			marker('b'),
		);
		const now = reworded(
			doc,
			'The lower river fell, as the station says, and it may fall',
		);
		expect(now?.toJSON()).toEqual(
			page(
				text('The '),
				text('lower', 'emphasis'),
				text(' river fell,'),
				marker('a'),
				text(' as the '),
				link,
				text(' says, and it may fall'),
				marker('b'),
			).toJSON(),
		);
	});

	it.each([
		[
			'a footnote',
			page(text('It fell'), marker('a'), text(' fast'), marker('b')),
			'It sank slowly',
		],
		[
			'a footnote inside a word',
			page(text('It fell'), marker('a'), text('. Yes'), marker('b')),
			'It sank. Yes',
		],
		[
			'emphasis',
			page(text('It '), text('always', 'emphasis'), text(' fell'), marker('a')),
			'It often fell',
		],
		[
			'code',
			page(text('It had '), text('12 rpm', 'code'), marker('a')),
			'It had 11 rpm',
		],
		[
			'a line break',
			page(text('It fell'), line(), text('fast'), marker('a')),
			'It sank slowly',
		],
		[
			'a footnote between two words, where others come in',
			page(text('It fell,'), marker('a'), text(' and rose'), marker('b')),
			'It fell, perhaps, and rose',
		],
		[
			'emphasis at the end, where others come after it',
			page(text('It '), text('fell', 'strong'), marker('a')),
			'It fell once',
		],
		[
			'a footnote that words after it are taken from',
			page(text('It fell'), marker('a'), text(' fast'), marker('b')),
			'It fell',
		],
	])('is not put on the page over %s', (_, doc, softer) => {
		expect(reworded(doc, softer)).toBeNull();
	});

	it('is nothing to put on the page when it is the sentence, or empty', () => {
		const doc = page(text(WORDS), marker('a'));
		expect(
			editsFor(doc, { from: 1, to: doc.content.size - 1 }, WORDS),
		).toBeNull();
		expect(reworded(doc, '  ')).toBeNull();
	});
});
