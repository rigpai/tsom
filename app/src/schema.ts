import { type Mark as EditorMark, type Node, Schema } from 'prosemirror-model';
import type { Draft, DraftRun, Mark, Run } from './engine.ts';

/**
 * What the page can hold. It is the engine's tree, and no more, so the writer can make nothing that the engine cannot
 * write. A block that the writer cannot edit is one object, and the page knows it by a number of its own.
 */
export const schema = new Schema({
	nodes: {
		doc: { content: 'block+' },
		paragraph: {
			group: 'block',
			content: 'inline*',
			parseDOM: [{ tag: 'p' }],
			toDOM: () => ['p', 0],
		},
		heading: {
			group: 'block',
			content: 'inline*',
			defining: true,
			attrs: { level: { validate: 'number' } },
			parseDOM: [1, 2, 3, 4, 5, 6].map((level) => ({
				tag: `h${level}`,
				attrs: { level },
			})),
			// The styles of the bundle know a title and a heading. The level still says how deep it is.
			toDOM: ({ attrs }) => [
				`h${attrs['level']}`,
				{
					class: attrs['level'] === 1 ? 'ds-title' : 'ds-heading',
					'data-level': attrs['level'],
				},
				0,
			],
		},
		quote: {
			group: 'block',
			content: 'paragraph+',
			defining: true,
			parseDOM: [{ tag: 'blockquote' }],
			toDOM: () => ['blockquote', 0],
		},
		rule: {
			group: 'block',
			parseDOM: [{ tag: 'hr' }],
			toDOM: () => ['hr'],
		},
		kept: {
			group: 'block',
			atom: true,
			attrs: { id: { validate: 'number' } },
		},
		text: { group: 'inline' },
		marker: {
			group: 'inline',
			inline: true,
			atom: true,
			attrs: { label: { validate: 'string' } },
			toDOM: ({ attrs }) => ['sup', String(attrs['label'])],
		},
		break: {
			group: 'inline',
			inline: true,
			selectable: false,
			parseDOM: [{ tag: 'br' }],
			toDOM: () => ['br'],
			leafText: () => '\n',
		},
		html: {
			group: 'inline',
			inline: true,
			atom: true,
			attrs: { text: { validate: 'string' } },
			toDOM: ({ attrs }) => ['code', String(attrs['text'])],
		},
	},
	marks: {
		link: {
			inclusive: false,
			attrs: {
				href: { validate: 'string' },
				title: { default: '', validate: 'string' },
			},
			parseDOM: [
				{
					tag: 'a[href]',
					getAttrs: (link) => ({
						href: link.getAttribute('href') ?? '',
						title: link.getAttribute('title') ?? '',
					}),
				},
			],
			// The app's page opens nothing from elsewhere, so the address is only shown.
			toDOM: ({ attrs }) => [
				'span',
				{ class: 'app-address', title: attrs['href'] },
				0,
			],
		},
		strong: {
			parseDOM: [{ tag: 'strong' }, { tag: 'b' }],
			toDOM: () => ['strong', 0],
		},
		emphasis: {
			parseDOM: [{ tag: 'em' }, { tag: 'i' }],
			toDOM: () => ['em', 0],
		},
		strikethrough: {
			parseDOM: [{ tag: 's' }, { tag: 'del' }],
			toDOM: () => ['s', 0],
		},
		code: {
			code: true,
			parseDOM: [{ tag: 'code' }],
			toDOM: () => ['code', 0],
		},
	},
});

/** The runs of a sentence, or of some, as the editor holds them. */
export function inlineOf(runs: Run[]): Node[] {
	return runs.flatMap((run) => {
		switch (run.kind) {
			case 'words':
				return run.text === ''
					? []
					: schema.text(run.text, run.marks.map(editorMark));
			case 'code':
				return run.text === ''
					? []
					: schema.text(run.text, [
							...run.marks.map(editorMark),
							schema.mark('code'),
						]);
			case 'marker':
				return schema.node('marker', { label: run.label });
			case 'break':
				return schema.node('break');
			case 'html':
				return schema.node('html', { text: run.text });
		}
	});
}

function editorMark(mark: Mark): EditorMark {
	return mark.kind === 'link'
		? schema.mark('link', { href: mark.href, title: mark.title })
		: schema.mark(mark.kind);
}

/** A block as the engine takes it. `placeOf` gives the place in the file of a block that the writer cannot edit. */
export function draftOf(node: Node, placeOf: (id: number) => number): Draft {
	switch (node.type.name) {
		case 'heading':
			return {
				kind: 'heading',
				level: node.attrs['level'] as number,
				runs: runsOf(node),
			};
		case 'quote':
			return { kind: 'quote', paragraphs: node.children.map(runsOf) };
		case 'rule':
			return { kind: 'rule' };
		case 'kept':
			return { kind: 'kept', block: placeOf(node.attrs['id'] as number) };
		default:
			return { kind: 'paragraph', runs: runsOf(node) };
	}
}

function runsOf(textblock: Node): DraftRun[] {
	return textblock.children.map((node) => {
		switch (node.type.name) {
			case 'marker':
				return { kind: 'marker', label: node.attrs['label'] as string };
			case 'break':
				return { kind: 'break' };
			case 'html':
				return { kind: 'html', text: node.attrs['text'] as string };
			default:
				return {
					kind: schema.marks.code.isInSet(node.marks) ? 'code' : 'words',
					text: node.text ?? '',
					marks: node.marks.flatMap(engineMark),
				};
		}
	});
}

function engineMark({ type, attrs }: EditorMark): Mark[] {
	switch (type.name) {
		case 'link':
			return [
				{
					kind: 'link',
					href: attrs['href'] as string,
					title: attrs['title'] as string,
				},
			];
		case 'strong':
		case 'emphasis':
		case 'strikethrough':
			return [{ kind: type.name }];
		default:
			return [];
	}
}
