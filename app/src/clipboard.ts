import {
	DOMParser,
	DOMSerializer,
	Fragment,
	type Node,
	type ParseRule,
	Slice,
} from 'prosemirror-model';
import type { EditorProps } from 'prosemirror-view';
import type { Content } from './engine.ts';
import type { Kept } from './page.ts';
import { schema } from './schema.ts';

/** The blocks that the writer cannot edit. */
interface Store {
	kept: () => Map<number, Kept>;
	/** Takes one more block, and gives its number. */
	copy: (kept: Kept) => number;
}

/**
 * Cuts, copies and pastes. A marker and a block that the writer cannot edit mean something only in their own document, so
 * the clipboard names the page that they are from. Anywhere else, a marker is dropped and a block is a quotation.
 */
export function clipboardOf({
	kept,
	copy,
}: Store): Pick<
	EditorProps,
	'clipboardParser' | 'clipboardSerializer' | 'transformPasted'
> {
	const page = `${Date.now()}-${Math.random()}`;
	const { nodes, marks } = DOMSerializer.fromSchema(schema);
	const isOwn = (element: HTMLElement) => element.dataset['page'] === page;
	const rules: ParseRule[] = [
		{
			tag: '[data-kept]',
			node: 'kept',
			getAttrs: (element) => {
				const id = Number(element.dataset['kept']);
				const isHere =
					isOwn(element) && typeof kept().get(id)?.place === 'number';
				return isHere ? { id } : false;
			},
		},
		{
			tag: 'sup[data-marker]',
			node: 'marker',
			getAttrs: (element) =>
				isOwn(element) ? { label: element.dataset['marker'] } : false,
		},
		{ tag: 'sup[data-marker]', ignore: true },
		{
			tag: 'code[data-html]',
			node: 'html',
			getAttrs: (element) =>
				isOwn(element) ? { text: element.dataset['html'] } : false,
		},
	];
	return {
		clipboardParser: new DOMParser(schema, [
			...rules,
			...DOMParser.fromSchema(schema).rules,
		]),
		clipboardSerializer: new DOMSerializer(
			{
				...nodes,
				kept: ({ attrs }) => {
					const block = kept().get(attrs['id'] as number)?.block;
					return [
						'div',
						{ 'data-page': page, 'data-kept': attrs['id'] },
						[
							'blockquote',
							['p', block === undefined ? '' : wordsOf(block.content)],
						],
					];
				},
				marker: ({ attrs: { label } }) => [
					'sup',
					{ 'data-page': page, 'data-marker': label },
					String(label),
				],
				html: ({ attrs: { text } }) => [
					'code',
					{ 'data-page': page, 'data-html': text },
					String(text),
				],
			},
			{
				...marks,
				link: ({ attrs: { href, title } }) => ['a', { href, title }, 0],
			},
		),
		// A block that is still on the page gets a number of its own for its copy.
		transformPasted: (slice, view) => {
			const here = new Set(
				view.state.doc.children.map(({ attrs }) => attrs['id'] as unknown),
			);
			const renumber = (node: Node): Node => {
				const original = kept().get(node.attrs['id'] as number);
				if (
					node.type !== schema.nodes.kept ||
					original === undefined ||
					!here.has(node.attrs['id'])
				) {
					return node;
				}
				// The claims still stand at the first.
				const block = { ...original.block, claims: [] };
				return schema.node('kept', { id: copy({ ...original, block }) });
			};
			return new Slice(
				Fragment.from(slice.content.content.map(renumber)),
				slice.openStart,
				slice.openEnd,
			);
		},
	};
}

/** The words of a block, for a page that does not know it. */
function wordsOf(content: Content): string {
	switch (content.kind) {
		case 'anchor':
			return content.span;
		case 'as_is':
			return content.text;
		case 'footnote':
			return content.notes
				.flatMap((note) => (note.kind === 'anchor' ? [note.span] : []))
				.join(' ');
		default:
			return '';
	}
}
