import { Node } from 'prosemirror-model';
import { EditorState } from 'prosemirror-state';
import { describe, expect, it } from 'vitest';
import edits from '../example/edits.json';
import { claimsOf, claimsPlugin } from './claims.ts';
import type { Block, Content, ManuscriptDocument, Run } from './engine.ts';
import { blocksOf, changesOf, isChanged, pageOf, savedPage } from './page.ts';
import { recorded } from './recorded.ts';
import { schema } from './schema.ts';

const words = (text: string, claim: number | null = null): Run[] => [
	{ kind: 'words', text, marks: [] },
	...(claim === null
		? []
		: [
				{
					kind: 'marker',
					label: `m${claim}`,
					is_defined: true,
					claim,
				} as Run,
			]),
];
const paragraph = (...runs: Run[][]): Content => ({
	kind: 'paragraph',
	sentences: runs.map((sentence) => ({ line: 1, claims: [], runs: sentence })),
});
const table: Content = { kind: 'as_is', what: 'table', text: '| a |' };

function documentOf(...contents: Content[]): ManuscriptDocument {
	const blocks: Block[] = contents.map((content, at) => ({
		start: at,
		end: at + 1,
		line: at * 2 + 1,
		claims: [],
		content,
	}));
	return { version: '0', locked: null, file: 'a.md', blocks, claims: [] };
}

/** A page with some of its blocks put elsewhere. */
function arrange(document: ManuscriptDocument, order: (number | string)[]) {
	const page = pageOf(document);
	const nodes = order.map((one) =>
		typeof one === 'number'
			? page.doc.child(one)
			: schema.node('paragraph', null, one === '' ? [] : [schema.text(one)]),
	);
	const doc = schema.node('doc', null, nodes);
	return {
		changes: changesOf(doc, page.originals, page.kept),
		isChanged: isChanged(doc, page.originals),
	};
}

const P = (text: string) => ({
	kind: 'paragraph',
	runs: [{ kind: 'words', text, marks: [] }],
});

/** The words of each claim, in the order of their numbers. */
function claims(state: EditorState): string[] {
	const placed = [...claimsOf(state).places.claims];
	placed.sort((a, b) => a.claim - b.claim);
	return placed.map(
		({ claim, from, to }) =>
			`${claim} ${state.doc.textBetween(from, to, '|', '^')}`,
	);
}

describe('the page of a document', () => {
	it('is the document, with nothing to save', () => {
		for (const document of Object.values(recorded.documents)) {
			const { doc, originals, kept } = pageOf(document);
			doc.check();
			expect(doc.childCount).toBe(document.blocks.length);
			expect(changesOf(doc, originals, kept)).toEqual([]);
			expect(isChanged(doc, originals)).toBe(false);
		}
	});

	it('has a place to type when the file has no words', () => {
		const { doc, originals, kept } = pageOf(documentOf());
		doc.check();
		expect(doc.childCount).toBe(1);
		expect(changesOf(doc, originals, kept)).toEqual([]);
	});

	it('sends each run as the engine takes it', () => {
		const marks = [
			{ kind: 'link', href: 'https://a.example', title: 'A' },
			{ kind: 'strong' },
		] as const;
		const runs: Run[] = [
			{ kind: 'words', text: 'One', marks: [...marks] },
			{ kind: 'code', text: 'two', marks: [{ kind: 'strikethrough' }] },
			{ kind: 'break' },
			{ kind: 'html', text: '<br/>' },
			...words('end', 0),
		];
		const quote: Content = {
			kind: 'quote',
			paragraphs: [
				[{ line: 1, claims: [], runs }],
				[{ line: 2, claims: [], runs: words('b') }],
			],
		};
		const heading: Content = {
			kind: 'heading',
			level: 3,
			sentences: [{ line: 1, claims: [], runs: words('H') }],
		};
		const page = pageOf(documentOf(quote, heading, { kind: 'rule' }, table));
		const sent = changesOf(page.doc, [], page.kept);
		const marker = { kind: 'marker', label: 'm0' };
		expect(sent).toEqual([
			{
				from: 0,
				to: 0,
				blocks: [
					{
						kind: 'quote',
						paragraphs: [[...runs.slice(0, -1), marker], words('b')],
					},
					{ kind: 'heading', level: 3, runs: words('H') },
					{ kind: 'rule' },
					{ kind: 'kept', block: 3 },
				],
			},
		]);
	});
});

describe('what the writer changed', () => {
	const document = documentOf(
		paragraph(words('a')),
		paragraph(words('b')),
		table,
		paragraph(words('a')),
		paragraph(words('c')),
	);

	it.each([
		['one block', [0, 'B', 2, 3, 4], [{ from: 1, to: 2, blocks: [P('B')] }]],
		[
			'two blocks apart',
			['A', 1, 2, 3, 'C'],
			[
				{ from: 0, to: 1, blocks: [P('A')] },
				{ from: 4, to: 5, blocks: [P('C')] },
			],
		],
		[
			'a new block',
			[0, 'n', 1, 2, 3, 4],
			[{ from: 1, to: 1, blocks: [P('n')] }],
		],
		['a deletion', [0, 1, 3, 4], [{ from: 2, to: 3, blocks: [] }]],
		[
			'a move of a block that is kept',
			[2, 0, 1, 3, 4],
			[
				{ from: 0, to: 0, blocks: [{ kind: 'kept', block: 2 }] },
				{ from: 2, to: 3, blocks: [] },
			],
		],
		['everything gone', [''], [{ from: 0, to: 5, blocks: [] }]],
	])('is %s', (_, order, changes) => {
		expect(arrange(document, order as (number | string)[])).toEqual({
			changes,
			isChanged: true,
		});
	});

	it('is nothing when a paragraph has no words', () => {
		expect(arrange(document, [0, '', 1, 2, ' \t', 3, 4, ''])).toEqual({
			changes: [],
			isChanged: false,
		});
		// A space that does not break is a word to the engine.
		expect(arrange(document, [0, '\u00a0', 1, 2, 3, 4]).isChanged).toBe(true);
	});

	it('never names a block that has left the file', () => {
		const page = pageOf(document);
		const kept = new Map(
			[...page.kept].map(([id, one]) => [id, { ...one, place: null }]),
		);
		expect(() => changesOf(page.doc, [], kept)).toThrow(
			'no longer in the file',
		);
	});
});

describe('the claims', () => {
	const document = documentOf(
		paragraph(words('One two.', 0), [
			...words(' Three', 1),
			...words(' and four.', 2),
			...words(' Rest.'),
		]),
		paragraph(words('Five.', 3)),
	);
	const start = () => {
		const { doc, originals } = pageOf(document);
		return EditorState.create({ doc, plugins: [claimsPlugin(originals)] });
	};
	it('stand at their own words, with no space at either end', () => {
		expect(claims(start())).toEqual([
			'0 One two.^',
			'1 Three^',
			'2 and four.^',
			'3 Five.^',
		]);
	});

	it('follow what the writer types, and take nothing typed beside them', () => {
		const state = start();
		const { claims: placed } = claimsOf(state).places;
		const [, second] = placed;
		let next = state.apply(state.tr.insertText('!', (second?.from ?? 0) + 2));
		next = next.apply(next.tr.insertText('new', second?.from ?? 0));
		next = next.apply(next.tr.insertText('new', (second?.to ?? 0) + 4));
		expect(claims(next)).toEqual([
			'0 One two.^',
			'1 Th!ree^',
			'2 and four.^',
			'3 Five.^',
		]);
	});

	it('come back with their words', () => {
		const state = start();
		const { doc } = state;
		const without = state.apply(state.tr.delete(0, doc.child(0).nodeSize));
		expect(claims(without)).toEqual(['3 Five.^']);
		// An undo makes the paragraph again, and it is not the same object.
		const same = Node.fromJSON(schema, doc.child(0).toJSON());
		const again = without.apply(without.tr.insert(0, same));
		expect(claims(again)).toEqual(claims(state));
	});

	it('are marked once when a paragraph is there twice', () => {
		const state = start();
		const twice = state.apply(state.tr.insert(0, state.doc.child(1)));
		expect(claims(twice)).toEqual(claims(state));
	});
});

describe('after a save', () => {
	it('the page keeps its own words, and takes the places of the file', () => {
		const before = documentOf(table, paragraph(words('a')));
		const page = pageOf(before);
		const doc = schema.node('doc', null, [
			schema.node('paragraph', null, [schema.text('new  words')]),
			schema.node('paragraph'),
			...page.doc.children,
		]);
		const after = documentOf(
			paragraph(words('new words')),
			table,
			paragraph(words('a')),
		);
		const saved = savedPage(doc, after, page.kept);
		expect(saved?.kept.get(0)?.place).toBe(1);
		expect(saved?.originals.map(({ node }) => node)).toEqual(blocksOf(doc));
		expect(
			changesOf(doc, saved?.originals ?? [], saved?.kept ?? page.kept),
		).toEqual([]);
	});

	it('the page is read again when the two do not agree', () => {
		const page = pageOf(documentOf(table, paragraph(words('a'))));
		expect(savedPage(page.doc, documentOf(table), page.kept)).toBeNull();
		const other = documentOf(paragraph(words('a')), table);
		expect(savedPage(page.doc, other, page.kept)).toBeNull();
	});

	it('a block that is gone has no place', () => {
		const page = pageOf(documentOf(table, paragraph(words('a'))));
		const doc = schema.node('doc', null, [page.doc.child(1)]);
		const saved = savedPage(doc, documentOf(paragraph(words('a'))), page.kept);
		expect(saved?.kept.get(0)?.place).toBeNull();
	});
});

it('agrees with the recorded edits about their shape', () => {
	expect(
		recorded.saves.map(({ file, changes }) => ({ file, changes })),
	).toEqual(edits);
});
