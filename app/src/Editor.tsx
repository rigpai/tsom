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
import { Editing } from './editing.ts';
import type { Change, ManuscriptDocument } from './engine.ts';
import { KeptBlock, type Reading } from './Kept.tsx';
import type { Kept } from './page.ts';
import { Toolbar } from './Toolbar.tsx';

/** What the rest of the app may ask of the page. */
export interface Writing {
	/** Saves what the writer changed. It fails with the engine's reason, and the page then stays as it is. */
	save(): Promise<void>;
}

interface EditorProps extends Reading {
	ref: Ref<Writing>;
	isDirty: boolean;
	onDirty: (isDirty: boolean) => void;
	onSave: () => void;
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

	useImperativeHandle(
		props.ref,
		() => ({ save: async () => current.current?.save() }),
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
