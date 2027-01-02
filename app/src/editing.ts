import { closeHistory, history } from 'prosemirror-history';
import type { Node } from 'prosemirror-model';
import { EditorState, TextSelection } from 'prosemirror-state';
import { Mapping } from 'prosemirror-transform';
import { EditorView } from 'prosemirror-view';
import {
	aim,
	aimAt,
	answered,
	below,
	citingPlugin,
	freshLabel,
	isAt,
	newAnchor,
	type Place,
	targetOf,
	wordsIn,
} from './citing.ts';
import {
	claimInHand,
	claimsOf,
	claimsPlugin,
	isKept,
	NOWHERE,
	tell,
} from './claims.ts';
import { clipboardOf } from './clipboard.ts';
import { keys } from './commands.ts';
import type { Answer, Change, Content, ManuscriptDocument } from './engine.ts';
import {
	changesOf,
	isChanged,
	isLost,
	type Kept,
	type PlacedClaim,
	pageOf,
	placesIn,
	savedPage,
} from './page.ts';
import { editsFor, passageInHand } from './rewording.ts';
import { schema } from './schema.ts';

/** What the editor tells the page around it. */
interface Listener {
	write: (version: string, changes: Change[]) => Promise<ManuscriptDocument>;
	onSaved: (document: ManuscriptDocument, selected: number | null) => void;
	onSelect: (claim: number) => void;
	onDirty: (isDirty: boolean) => void;
	setState: (state: EditorState) => void;
	setKept: (kept: Map<number, Kept>) => void;
	/** Changes where the page draws the blocks that the writer cannot edit. */
	setHoles: (
		change: (holes: Map<HTMLElement, number>) => Map<HTMLElement, number>,
	) => void;
}

/** Marks an edit that the writer made from a panel. Their place on the page may be in another claim than the panel's. */
const FROM_PANEL = 'from panel';

const ROOM = { top: 128, bottom: 48, left: 0, right: 0 };

/** One document in an editor, from when it was read until another takes its place. */
export class Editing {
	readonly view: EditorView;
	/** The document that the file is, as far as this page knows. */
	document: ManuscriptDocument;
	#kept: Map<number, Kept>;
	readonly #listener: Listener;
	#history = history();
	/** What the writer typed since a save began. */
	#since: Mapping | null = null;
	#saving: Promise<void> = Promise.resolve();

	constructor(
		place: HTMLElement,
		document: ManuscriptDocument,
		listener: Listener,
	) {
		const { doc, originals, kept } = pageOf(document);
		this.document = document;
		this.#kept = kept;
		this.#listener = listener;
		const isLocked = document.locked !== null;
		const claims = claimsPlugin(originals);
		const plugins = [...keys, claims, citingPlugin(), this.#history];
		this.view = new EditorView(place, {
			state: EditorState.create({ doc, plugins }),
			editable: () => !isLocked,
			// The masthead and the toolbar cover the top of the window.
			scrollThreshold: ROOM,
			scrollMargin: ROOM,
			attributes: isLocked
				? {}
				: {
						role: 'textbox',
						'aria-multiline': 'true',
						'aria-label': 'Text of the manuscript',
					},
			nodeViews: { kept: (node) => this.#hole(node) },
			...clipboardOf({
				kept: () => this.#kept,
				copy: (one) => this.#add(one),
			}),
			handleDOMEvents: {
				click: (_, event) => {
					const claim =
						event.target instanceof Element
							? event.target.closest<HTMLElement>('[data-claim]')
							: null;
					if (claim !== null) {
						listener.onSelect(Number(claim.dataset['claim']));
					}
					return false;
				},
			},
			dispatchTransaction: (tr) => {
				const state = this.view.state.apply(tr);
				this.view.updateState(state);
				if (tr.docChanged) {
					this.#since?.appendMapping(tr.mapping);
					this.#tellDirty();
				}
				if (
					(tr.docChanged || tr.selectionSet) &&
					tr.getMeta(FROM_PANEL) !== true
				) {
					const claim = claimInHand(state, this.#kept);
					if (claim !== null && claim !== claimsOf(state).selected) {
						listener.onSelect(claim);
					}
				}
				listener.setState(state);
			},
		});
		listener.setKept(kept);
		listener.setState(this.view.state);
		listener.onDirty(false);
	}

	/** Gives a block that the writer cannot edit a number on this page. */
	#add(one: Kept): number {
		const id = this.#kept.size;
		this.#kept = new Map(this.#kept).set(id, one);
		this.#listener.setKept(this.#kept);
		return id;
	}

	/** A block that the file does not have yet. */
	#make(content: Content): Node {
		const block = { start: 0, end: 0, line: 0, claims: [], content };
		return schema.node('kept', { id: this.#add({ place: null, block }) });
	}

	#content(id: unknown): Content | undefined {
		return this.#kept.get(id as number)?.block.content;
	}

	/** Takes aim at the sentence that the writer is in, and gives its words. `null` when they are in none. */
	aim(): string | null {
		const { state } = this.view;
		const target = aim(state);
		this.view.dispatch(aimAt(state.tr, target));
		return target === null ? null : wordsIn(state.doc, target);
	}

	stopCiting() {
		// ProseMirror has mapped the selection through any edits and the new marker.
		this.view.focus();
		this.view.dispatch(aimAt(this.view.state.tr, null).scrollIntoView());
	}

	/**
	 * Puts an anchor on the page, in a footnote of the sentence that the page took aim at, or as a quotation below it. It
	 * gives the anchor's place, or `null` when the sentence is gone.
	 */
	cite(node: string, span: string, isQuoted: boolean): Place | null {
		const { state } = this.view;
		const { doc, tr } = state;
		const target = targetOf(state);
		if (target === null) {
			return null;
		}
		const anchor = newAnchor(node, span);
		const end = below(
			doc,
			target.to,
			(id) => this.#content(id)?.kind === 'footnote',
		);
		if (isQuoted) {
			tr.insert(end, this.#make({ kind: 'anchor', ...anchor }));
			this.view.dispatch(aimAt(tr, null));
			return { line: 0, label: null };
		}
		const here = doc.children.flatMap(({ attrs }) => {
			const content = this.#content(attrs['id']);
			return content === undefined ? [] : [content];
		});
		const label = freshLabel(node, doc, here);
		const notes = [{ kind: 'anchor' as const, ...anchor }];
		tr.insert(end, this.#make({ kind: 'footnote', label, notes }));
		tr.insert(target.to, schema.node('marker', { label }));
		tr.setSelection(TextSelection.create(tr.doc, target.to + 1));
		this.view.dispatch(aimAt(tr, null));
		return { line: 0, label };
	}

	/** Puts the writer's answer to a refusal in the footnote of an anchor. It says whether the anchor is still there. */
	answer(place: Place, answer: Omit<Answer, 'line'>): boolean {
		const { doc, tr } = this.view.state;
		let isThere = false;
		doc.forEach((node, at) => {
			const content = this.#content(node.attrs['id']);
			if (isThere || content?.kind !== 'footnote' || !isAt(content, place)) {
				return;
			}
			const notes = answered(content.notes, place, answer);
			const old = this.#kept.get(node.attrs['id'] as number);
			if (notes !== null && old !== undefined) {
				const block = { ...old.block, content: { ...content, notes } };
				tr.setNodeAttribute(at, 'id', this.#add({ place: null, block }));
				isThere = true;
			}
		});
		if (isThere) {
			this.view.dispatch(tr.setMeta(FROM_PANEL, true));
		}
		return isThere;
	}

	/** Makes the sentence in hand into `softer`, as one edit. It says whether it could. */
	reword(softer: string): boolean {
		const { state } = this.view;
		const passage = passageInHand(state);
		const edits = passage && editsFor(state.doc, passage, softer);
		if (edits === null) {
			return false;
		}
		const { tr } = state;
		for (const { from, to, words } of edits) {
			if (words === '') {
				tr.delete(from, to);
			} else {
				tr.replaceWith(from, to, schema.text(words));
			}
		}
		// What the writer typed a moment ago is an edit of its own, so one undo takes back only this.
		this.view.dispatch(closeHistory(tr).setMeta(FROM_PANEL, true));
		return true;
	}

	#tellDirty() {
		const { state } = this.view;
		this.#listener.onDirty(isChanged(state.doc, claimsOf(state).originals));
	}

	show(selected: number | null, failed: Set<number>) {
		// Another document has taken this one's place, and the page tells that one too.
		if (this.view.isDestroyed) {
			return;
		}
		this.view.dispatch(
			tell(this.view.state, { kind: 'shown', selected, failed }),
		);
	}

	/** Saves one after another. What was typed during a save waits for the next. */
	save(): Promise<void> {
		this.#saving = this.#saving.catch(() => {}).then(() => this.#save());
		return this.#saving;
	}

	async #save() {
		const { doc } = this.view.state;
		const claims = claimsOf(this.view.state);
		const changes = changesOf(doc, claims.originals, this.#kept);
		if (changes.length === 0) {
			return;
		}
		const inHand = claims.places.claims.find(
			({ claim }) => claim === claims.selected,
		);
		// The writer may be at a marker that makes a claim once it is saved.
		const { selection } = this.view.state;
		const isNew =
			!isKept(selection) && claimInHand(this.view.state, this.#kept) === null;
		const since = new Mapping();
		this.#since = since;
		let document: ManuscriptDocument;
		try {
			document = await this.#listener.write(this.document.version, changes);
		} finally {
			this.#since = null;
		}
		if (this.view.isDestroyed) {
			return;
		}
		const saved = savedPage(doc, document, this.#kept);
		if (saved === null) {
			// The app then shows the document as it was read, in a new page.
			this.#listener.onSaved(document, null);
			return;
		}
		const { originals, kept } = saved;
		const places = placesIn(doc, originals, NOWHERE, (at) => at);
		const selected =
			(isNew ? claimAt(places.claims, selection.head - 1) : null) ??
			(inHand === undefined
				? this.#sameKept(claims.selected, kept)
				: claimAt(places.claims, inHand.from));
		const hasLost = [...kept.keys()].some((id) => isLost(id, this.#kept, kept));
		this.document = document;
		this.#kept = kept;
		const move = (at: number, side: number) => since.map(at, side);
		this.view.dispatch(
			tell(this.view.state, {
				kind: 'saved',
				originals,
				places: placesIn(this.view.state.doc, originals, places, move),
			}),
		);
		if (hasLost) {
			this.#forget();
		}
		this.#listener.setKept(kept);
		this.#tellDirty();
		this.#listener.onSaved(document, selected);
	}

	/** An undo cannot bring back a block that has left the file, because the page never knew how it was written. */
	#forget() {
		const { state } = this.view;
		const others = state.plugins.filter((plugin) => plugin !== this.#history);
		this.#history = history();
		this.view.updateState(
			state
				.reconfigure({ plugins: others })
				.reconfigure({ plugins: [...others, this.#history] }),
		);
		this.#listener.setState(this.view.state);
	}

	/** The claim that stands where `claim` did, in a block that the writer cannot edit. */
	#sameKept(claim: number | null, now: Map<number, Kept>): number | null {
		for (const [id, { block }] of this.#kept) {
			const at = claim === null ? -1 : block.claims.indexOf(claim);
			const next = now.get(id);
			if (at >= 0 && next !== undefined && next.place !== null) {
				return next.block.claims[at] ?? null;
			}
		}
		return null;
	}

	/** A place for the page to draw a block that the writer cannot edit. */
	#hole(node: Node) {
		const dom = window.document.createElement('div');
		dom.className = 'app-kept';
		const id = node.attrs['id'] as number;
		this.#listener.setHoles((holes) => new Map(holes).set(dom, id));
		return {
			dom,
			// The page draws it, and the writer may still choose it.
			ignoreMutation: ({ type }: { type: string }) => type !== 'selection',
			// A footnote opens and closes by itself.
			stopEvent: (event: Event) =>
				event.target instanceof Element &&
				event.target.closest('summary') !== null,
			destroy: () =>
				this.#listener.setHoles((holes) => {
					const rest = new Map(holes);
					rest.delete(dom);
					return rest;
				}),
		};
	}
}

const claimAt = (claims: PlacedClaim[], at: number): number | null =>
	claims.find(({ from, to }) => from <= at && at < to)?.claim ?? null;
