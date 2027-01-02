import type { EditorState } from 'prosemirror-state';
import {
	type Ref,
	useEffect,
	useImperativeHandle,
	useLayoutEffect,
	useRef,
	useState,
} from 'react';
import { createPortal } from 'react-dom';
import 'prosemirror-view/style/prosemirror.css';
import { aim, type Place, targetOf, wordsIn } from './citing.ts';
import { Editing } from './editing.ts';
import type { Answer, Change, ManuscriptDocument } from './engine.ts';
import { KeptBlock, type Reading } from './Kept.tsx';
import type { Kept } from './page.ts';
import { editsFor, passageInHand } from './rewording.ts';
import { Toolbar } from './Toolbar.tsx';

/** What the rest of the app may ask of the page. */
export interface Writing {
	/** Saves what the writer changed. It fails with the engine's reason, and the page then stays as it is. */
	save(): Promise<void>;
	/** Puts an anchor on the page, for the sentence that the writer chose to cite. `null` when it is gone. */
	cite(node: string, span: string, isQuoted: boolean): Place | null;
	/** Puts an answer below an anchor of the page. It says whether the anchor is still there. */
	answer(place: Place, answer: Omit<Answer, 'line'>): boolean;
	/** Makes the sentence in hand into these words. It says whether it could. */
	reword(softer: string): boolean;
	stopCiting(): void;
}

/** The sentence of the claim in hand, as the page has it now. */
export interface InHand {
	/** The words that the claim's footnote supports. */
	words: string;
	/** The claims of the sentence up to the one in hand, by their place in the document's claims. */
	claims: number[];
	/** Whether the page can make the sentence into these words, and lose no footnote and no emphasis. */
	canBecome: (softer: string) => boolean;
}

interface EditorProps extends Reading {
	ref: Ref<Writing>;
	isDirty: boolean;
	onDirty: (isDirty: boolean) => void;
	onSave: () => void;
	/** Takes the words that the writer wants to cite. */
	onCite: (words: string) => void;
	/** Takes the words to cite each time that they change on the page. `null` when there are none. */
	onAimed: (words: string | null) => void;
	/** Takes the sentence in hand each time that it changes. `null` when the writer cannot edit it. */
	onInHand: (sentence: InHand | null) => void;
	/** Writes the changes to this version of the document. */
	write: (version: string, changes: Change[]) => Promise<ManuscriptDocument>;
	/** Takes the document as it is after a save, and where the claim in hand went. */
	onSaved: (document: ManuscriptDocument, selected: number | null) => void;
}

/** The document, to read and to edit. It says nothing of Markdown, and it never saves by itself. */
export function Editor(props: EditorProps) {
	const { document, selected, verdicts } = props;
	const place = useRef<HTMLDivElement>(null);
	const current = useRef<Editing | null>(null);
	const latest = useRef(props);
	const [editing, setEditing] = useState<Editing | null>(null);
	const [state, setState] = useState<EditorState | null>(null);
	const [kept, setKept] = useState<Map<number, Kept>>(new Map());
	const [holes, setHoles] = useState<Map<HTMLElement, number>>(new Map());

	useLayoutEffect(() => {
		latest.current = props;
	});

	// Another file has a page of its own. The page is made again when another program changed the file. After a save it is not: the
	// writer's place, and what an undo brings back, stay.
	useLayoutEffect(() => {
		const now = current.current;
		const isShown = now?.document.version === document.version;
		if (place.current === null || isShown) {
			return;
		}
		now?.view.destroy();
		current.current = new Editing(place.current, document, {
			write: (version, changes) => latest.current.write(version, changes),
			onSaved: (...saved) => latest.current.onSaved(...saved),
			onSelect: (claim) => latest.current.onSelect(claim),
			onDirty: (isDirty) => latest.current.onDirty(isDirty),
			setState,
			setKept,
			setHoles,
		});
		setEditing(current.current);
	}, [document]);
	useEffect(
		() => () => {
			current.current?.view.destroy();
			current.current = null;
		},
		[],
	);

	useLayoutEffect(() => {
		const failed = (verdicts ?? []).filter((verdict) => verdict.failed);
		editing?.show(selected, new Set(failed.map(({ claim }) => claim)));
	}, [editing, selected, verdicts]);

	const target = state === null ? null : targetOf(state);
	const aimed =
		state === null || target === null ? null : wordsIn(state.doc, target);
	useEffect(() => latest.current.onAimed(aimed), [aimed]);

	const passage =
		state === null || document.locked !== null ? null : passageInHand(state);
	// The same sentence can move on the page, and it can get emphasis and keep its words.
	const look =
		state === null || passage === null
			? null
			: JSON.stringify([
					passage.claims,
					state.doc.slice(passage.from, passage.to).toJSON(),
				]);
	const now = useRef({ state, passage });
	useLayoutEffect(() => {
		now.current = { state, passage };
	});
	useEffect(() => {
		const { state: page, passage: here } = now.current;
		latest.current.onInHand(
			look === null || page === null || here === null
				? null
				: {
						words: wordsIn(page.doc, here),
						claims: here.claims,
						canBecome: (softer) => editsFor(page.doc, here, softer) !== null,
					},
		);
	}, [look]);

	useImperativeHandle(
		props.ref,
		() => ({
			save: async () => current.current?.save(),
			cite: (...anchor) => current.current?.cite(...anchor) ?? null,
			answer: (...answer) => current.current?.answer(...answer) ?? false,
			reword: (softer) => current.current?.reword(softer) ?? false,
			stopCiting: () => current.current?.stopCiting(),
		}),
		[],
	);

	return (
		<>
			{document.locked === null ? (
				state !== null &&
				editing !== null && (
					<Toolbar
						view={editing.view}
						state={state}
						isDirty={props.isDirty}
						onSave={props.onSave}
						canCite={aim(state) !== null}
						onCite={() => {
							const words = editing.aim();
							if (words !== null) {
								props.onCite(words);
							}
						}}
					/>
				)
			) : (
				<p className="app-locked">
					You can read this file here, and not edit it: {document.locked}.
				</p>
			)}
			<article ref={place} className="ts-manuscript" aria-label="Manuscript" />
			{[...holes].map(([hole, id]) => {
				const block = kept.get(id)?.block;
				return (
					block !== undefined &&
					createPortal(<KeptBlock block={block} reading={props} />, hole, id)
				);
			})}
		</>
	);
}
