import type { Node } from 'prosemirror-model';
import {
	type EditorState,
	NodeSelection,
	Plugin,
	PluginKey,
	type Selection,
} from 'prosemirror-state';
import { Decoration, DecorationSet } from 'prosemirror-view';
import { idOfClaim, idOfLine } from './Kept.tsx';
import {
	type Kept,
	type Original,
	type PlacedClaim,
	type Places,
	placesIn,
} from './page.ts';
import { schema } from './schema.ts';

/** What the page says of the claims. yidam gave each verdict, and the page only shows it. */
interface Shown {
	selected: number | null;
	failed: Set<number>;
}

interface Claims extends Shown {
	originals: Original[];
	places: Places;
	marks: DecorationSet;
}

type News =
	| ({ kind: 'shown' } & Shown)
	/** The file has these blocks now. `places` says where the document's claims stand on the page. */
	| { kind: 'saved'; originals: Original[]; places: Places };

const key = new PluginKey<Claims>('claims');

export const NOWHERE: Places = { claims: [], headings: [] };
const stay = (at: number) => at;

/** Marks each claim on the page. The marks are no part of the writer's text, so an undo never touches them. */
export function claimsPlugin(originals: Original[]): Plugin<Claims> {
	const draw = (doc: Node, claims: Omit<Claims, 'marks'>): Claims => ({
		...claims,
		marks: marksOf(doc, claims),
	});
	return new Plugin<Claims>({
		key,
		state: {
			init: (_, { doc }) =>
				draw(doc, {
					originals,
					places: placesIn(doc, originals, NOWHERE, stay),
					selected: null,
					failed: new Set(),
				}),
			apply: (tr, claims, _, { doc }) => {
				const news = tr.getMeta(key) as News | undefined;
				if (news === undefined && !tr.docChanged) {
					return claims;
				}
				const next = { ...claims, ...news };
				if (tr.docChanged || news?.kind === 'saved') {
					next.places = placesIn(doc, next.originals, next.places, (at, side) =>
						tr.mapping.map(at, side),
					);
				}
				return draw(doc, next);
			},
		},
		props: {
			decorations: (state) => key.getState(state)?.marks,
		},
	});
}

export const claimsOf = (state: EditorState): Claims => {
	const claims = key.getState(state);
	if (claims === undefined) {
		throw new Error('This editor does not mark claims.');
	}
	return claims;
};

export const tell = (state: EditorState, news: News) =>
	state.tr.setMeta(key, news).setMeta('addToHistory', false);

function marksOf(doc: Node, claims: Omit<Claims, 'marks'>): DecorationSet {
	const { places, selected, failed } = claims;
	const inHand = places.claims.find(({ claim }) => claim === selected);
	const marks = places.headings.flatMap(({ line, at }) => {
		const size = doc.nodeAt(at)?.nodeSize ?? 0;
		return [Decoration.node(at, at + size, { id: idOfLine(line) })];
	});
	for (const placed of places.claims) {
		marks.push(...marksOfClaim(doc, placed, inHand));
		if (failed.has(placed.claim)) {
			marks.push(
				Decoration.widget(placed.to, failedMark, {
					side: -1,
					marks: [],
					key: `failed ${placed.claim}`,
				}),
			);
		}
	}
	return DecorationSet.create(doc, marks);
}

/** One mark for each piece of the claim's text. Only the first has the claim's id. */
function marksOfClaim(
	doc: Node,
	{ claim, sentence, from, to }: PlacedClaim,
	inHand: PlacedClaim | undefined,
): Decoration[] {
	const isSelected = inHand?.claim === claim;
	// A later marker supports all the words before it in the sentence.
	const isRead =
		isSelected || (inHand?.sentence === sentence && from < inHand.from);
	const marks: Decoration[] = [];
	doc.nodesBetween(from, to, (node, at) => {
		if (node.isInline) {
			marks.push(
				Decoration.inline(
					Math.max(at, from),
					Math.min(at + node.nodeSize, to),
					{
						class: 'app-claim',
						'data-claim': String(claim),
						'data-read': String(isRead),
						...(marks.length === 0 && { id: idOfClaim(claim) }),
						...(isSelected && { 'aria-current': 'true' }),
					},
				),
			);
		}
	});
	return marks;
}

/** It says that the check failed the claim, and never why: the panel does. */
function failedMark(): HTMLElement {
	const mark = document.createElement('span');
	mark.className = 'app-failed';
	mark.title = 'The check failed this claim';
	const sign = document.createElement('span');
	sign.ariaHidden = 'true';
	sign.textContent = '!';
	const words = document.createElement('span');
	words.className = 'app-hidden';
	words.textContent = ' The check failed this claim. ';
	mark.append(sign, words);
	return mark;
}

/** Whether the writer has chosen a block that they cannot edit. */
export const isKept = (selection: Selection): selection is NodeSelection =>
	selection instanceof NodeSelection &&
	selection.node.type === schema.nodes.kept;

/** The claim that the writer's place on the page is in. */
export function claimInHand(
	state: EditorState,
	kept: Map<number, Kept>,
): number | null {
	const { selection } = state;
	if (isKept(selection)) {
		const id = selection.node.attrs['id'] as number;
		return kept.get(id)?.block.claims[0] ?? null;
	}
	const at = selection.head;
	const { claims } = claimsOf(state).places;
	// Where two claims meet, the place after the first one's marker is still the first one's.
	const found =
		claims.find(({ from, to }) => from < at && at <= to) ??
		claims.find(({ from }) => from === at);
	return found?.claim ?? null;
}
