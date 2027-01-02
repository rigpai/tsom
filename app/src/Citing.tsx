import {
	Fragment,
	type ReactNode,
	type RefObject,
	useEffect,
	useId,
	useRef,
	useState,
} from 'react';
import {
	Badge,
	Button,
	Card,
	EvidenceQuote,
	EvidenceRefusal,
	MatchText,
	SearchField,
	SearchResults,
	Textarea,
} from '../../vendor/tsom/design/index.js';
import type { Alone } from './asking.ts';
import type { Place } from './citing.ts';
import type { Engine, NodeText, Passage, Search, Suggested } from './engine.ts';
import { type Load, useLoad } from './load.ts';
import { SuggestPart, useSuggestions } from './Suggest.tsx';

/** What the writer is doing with the corpus. */
export type Citing =
	| { kind: 'searching'; words: string }
	/** The anchor is on the page, and not in the file yet. */
	| {
			kind: 'added';
			place: Place;
			node: string;
			span: string;
			refusals: string[];
			/** Those that wait for the writer's answer. */
			open: string[];
			isSaved: boolean;
	  };

interface Chosen {
	node: string;
	span: string;
	refusals: string[];
}

/** Gives an answer to the page. It says whether the page took it. */
export type OnAnswer = (
	place: Place,
	answer: { node: string; refusal: string; answer: string },
) => boolean;

/** Finds words of the corpus for the sentence in hand. The writer picks them, and nothing here picks for them. */
export function CitePanel({
	engine,
	root,
	file,
	citing,
	sentence,
	alone,
	onSetUp,
	onCite,
	onAnswer,
	onClose,
	children,
}: {
	engine: Engine;
	root: string;
	file: string;
	citing: Citing;
	/** The words to cite as the page has them now. `null` when they are gone. */
	sentence: string | null;
	alone: Alone;
	/** Opens the notice, the consent and the key. */
	onSetUp: () => void;
	onCite: (chosen: Chosen, isQuoted: boolean) => void;
	onAnswer: OnAnswer;
	onClose: () => void;
	/** What the check says of the anchor, once it is in the file. */
	children?: ReactNode;
}) {
	const heading = useId();
	const isSearching = citing.kind === 'searching';
	const top = useRef<HTMLDivElement>(null);
	// A fresh request can arrive while Cite is open. Saving or answering must keep focus in place.
	const request = citing.kind === 'searching' ? citing : null;
	useEffect(() => {
		const panel = top.current?.parentElement;
		if (request && panel) panel.scrollTop = 0;
		top.current?.focus({ preventScroll: true });
		const stacked = window.matchMedia?.('(width < 48rem)').matches;
		top.current?.scrollIntoView({ block: stacked ? 'start' : 'nearest' });
	}, [request]);
	return (
		<Card
			as="aside"
			aria-labelledby={heading}
			className="ts-evidence ds-stack app-panel"
		>
			<div
				id="evidence"
				tabIndex={-1}
				ref={top}
				className="ds-row app-panel-head"
			>
				<h2 id={heading} className="ds-heading">
					{isSearching ? 'Cite' : 'Cited'}
				</h2>
				<Button variant="ghost" size="sm" onClick={onClose}>
					{isSearching ? 'Cancel' : 'Done'}
				</Button>
			</div>
			{citing.kind === 'searching' ? (
				<Finder
					key={citing.words}
					engine={engine}
					root={root}
					file={file}
					words={citing.words}
					sentence={sentence}
					alone={alone}
					onSetUp={onSetUp}
					onCite={onCite}
				/>
			) : (
				<>
					<div className="ds-stack" aria-live="polite">
						{citing.isSaved ? (
							children
						) : (
							<p>The anchor is on the page. Save, and yidam checks it.</p>
						)}
					</div>
					<section className="app-part">
						<div className="app-node">{citing.node}</div>
						<EvidenceQuote>{citing.span}</EvidenceQuote>
					</section>
					{citing.refusals.map((refusal) => (
						<AnswerForm
							key={refusal}
							refusal={refusal}
							onAnswer={(answer) =>
								onAnswer(citing.place, { node: citing.node, refusal, answer })
							}
						/>
					))}
				</>
			)}
		</Card>
	);
}

function focusInPanel(control: HTMLElement | null) {
	control?.focus({ preventScroll: true });
	control?.scrollIntoView({ block: 'nearest' });
}

// Only move focus when the open node replaces the results, never when its text arrives.
function focusBack(row: HTMLDivElement | null) {
	if (row) focusInPanel(row.querySelector('button'));
}

function Finder({
	engine,
	root,
	file,
	words,
	sentence,
	alone,
	onSetUp,
	onCite,
}: {
	engine: Engine;
	root: string;
	file: string;
	words: string;
	sentence: string | null;
	alone: Alone;
	onSetUp: () => void;
	onCite: (chosen: Chosen, isQuoted: boolean) => void;
}) {
	const [query, setQuery] = useState(words);
	const [found, ask, clearResults] = useLoad<Search>();
	const [node, askNode, closeNode] = useLoad<NodeText>();
	/** The passage that the open node was opened for. */
	const [suggested, setSuggested] = useState<Suggested | null>(null);
	const [asked, suggest, isBusy] = useSuggestions({
		engine,
		root,
		file,
		sentence,
		alone,
		onSetUp,
	});
	// A suggested passage and a search hit can lead to the same node.
	const origin = useRef<string | Suggested | null>(null);
	const restore = (
		item: string | Suggested,
		button: HTMLButtonElement | null,
	) => {
		if (button && origin.current === item) {
			origin.current = null;
			focusInPanel(button);
		}
	};
	const searchInput = useRef<HTMLInputElement>(null);
	useEffect(() => {
		// After the buttons mount, a remaining origin means the suggestion is gone.
		if (node.state === 'none' && origin.current !== null) {
			origin.current = null;
			focusInPanel(searchInput.current);
		}
	}, [node.state]);
	const open = (name: string, passage: Suggested | null) => {
		origin.current = passage ?? name;
		setSuggested(passage);
		void askNode(() => engine.readNode(root, name));
	};
	useEffect(() => {
		void ask(() => engine.search(root, words));
	}, [ask, engine, root, words]);
	return (
		<>
			<blockquote className="app-aimed">{words}</blockquote>
			<SuggestPart
				restore={restore}
				asked={asked}
				isBusy={isBusy}
				sentence={sentence}
				onSuggest={() => void suggest()}
				onOpen={
					node.state === 'none'
						? (passage) => open(passage.node, passage)
						: null
				}
			/>
			<SearchField
				inputRef={searchInput}
				clearLabel="Clear search"
				placeholder="Words or a node name"
				label="Search the corpus"
				value={query}
				busy={found.state === 'loading'}
				onChange={(value) => {
					origin.current = null;
					setQuery(value);
					closeNode();
					clearResults();
				}}
				onSearch={(next) => {
					origin.current = null;
					closeNode();
					void ask(() => engine.search(root, next));
				}}
			/>
			{node.state !== 'none' ? (
				<>
					<div className="ds-row" ref={focusBack}>
						<Button variant="subtle" size="sm" onClick={closeNode}>
							Back to the results
						</Button>
					</div>
					<NodeView node={node} suggested={suggested} onCite={onCite} />
				</>
			) : (
				<Results
					restore={restore}
					found={found}
					query={query}
					searchInput={searchInput}
					onRetry={() => void ask(() => engine.search(root, query.trim()))}
					onOpen={(hit) => open(hit, null)}
				/>
			)}
		</>
	);
}

/** Only the preview loses Markdown delimiters. The picker reads the original node. */
function Snippet({ text, query }: { text: string; query: string }) {
	const parts = text.split(/(\*\*[^*]+\*\*|\[[^\]\n]+\]\([^()\s]+\))/g);
	return (
		<span className="app-snippet">
			{parts.map((part, i) => {
				if (i % 2 === 0) return <MatchText key={i} text={part} query={query} />;
				if (part.startsWith('**'))
					return (
						<strong key={i}>
							<MatchText text={part.slice(2, -2)} query={query} />
						</strong>
					);
				return (
					<MatchText
						key={i}
						text={part.slice(1, part.indexOf(']('))}
						query={query}
					/>
				);
			})}
		</span>
	);
}

function Results({
	restore,
	found,
	query,
	searchInput,
	onRetry,
	onOpen,
}: {
	restore: (node: string, button: HTMLButtonElement | null) => void;
	found: Load<Search>;
	query: string;
	searchInput: RefObject<HTMLInputElement | null>;
	onRetry: () => void;
	onOpen: (node: string) => void;
}) {
	switch (found.state) {
		case 'none':
			return (
				<SearchResults state="idle" message="Search to see matching nodes." />
			);
		case 'loading':
			return <SearchResults state="loading" message="Searching." />;
		case 'failed':
			return (
				<SearchResults
					state="error"
					returnFocusRef={searchInput}
					onRetry={onRetry}
					message={`The search could not run. ${found.reason}`}
				/>
			);
		case 'ready': {
			const { hits, absence, by_words } = found.value;
			if (hits.length === 0) {
				return (
					<div className="ds-stack">
						<SearchResults
							state="empty"
							message={
								by_words
									? 'yidam found nothing by matching words.'
									: 'yidam found nothing.'
							}
						/>
						{absence && (
							<details className="app-absence">
								<summary>How yidam searched</summary>
								<p>{absence}</p>
							</details>
						)}
					</div>
				);
			}
			const count = `yidam found ${hits.length} ${hits.length === 1 ? 'node' : 'nodes'}.`;
			return (
				<SearchResults
					state="ready"
					message={
						by_words
							? `${count} It has no index here, so it compared words and not meanings.`
							: count
					}
				>
					<ol className="app-hits" aria-label="Nodes">
						{hits.map(({ node, label, snippet }) => (
							<li key={node}>
								<button
									ref={(button) => restore(node, button)}
									type="button"
									onClick={() => onOpen(node)}
								>
									<strong>
										<MatchText text={label} query={query} />
									</strong>
									<span className="app-node">
										<MatchText text={node} query={query} />
									</span>
									<Snippet text={snippet} query={query} />
								</button>
							</li>
						))}
					</ol>
				</SearchResults>
			);
		}
	}
}

/** Some pieces of one paragraph, side by side. */
interface Picked {
	passage: number;
	from: number;
	to: number;
}

const wordsOf = (passage: Passage, { from, to }: Picked) =>
	passage.pieces
		.slice(from, to + 1)
		.map(({ text }) => text)
		.join('');

function NodeView({
	node,
	suggested,
	onCite,
}: {
	node: Load<NodeText>;
	/** What a model pointed to in this node. Its words start as picked, and the writer can pick others. */
	suggested: Suggested | null;
	onCite: (chosen: Chosen, isQuoted: boolean) => void;
}) {
	/** `undefined` until the writer picks here. */
	const [own, setPicked] = useState<Picked | null>();
	if (node.state === 'failed') {
		return <p role="alert">The node could not be read. {node.reason}</p>;
	}
	if (node.state !== 'ready') {
		return <output className="app-said">Reading the node.</output>;
	}
	const { passages, label } = node.value;
	// The node may have changed since the model read it.
	const pointed = suggested === null ? undefined : passages[suggested.passage];
	const isThere =
		suggested !== null &&
		pointed !== undefined &&
		wordsOf(pointed, suggested) === suggested.span;
	const picked = own === undefined ? (isThere ? suggested : null) : own;
	return (
		<section className="app-part">
			<h3>{label ?? node.value.node}</h3>
			<p className="app-node">{node.value.node}</p>
			<p>
				{passages.length === 0
					? 'This node has no words to quote.'
					: 'Pick one sentence, or some that stand side by side.'}
			</p>
			{suggested !== null && !isThere && (
				<p role="alert">
					The node has changed since the model read it, so none of it is picked.
				</p>
			)}
			{passages.map((one, at) => (
				<Fragment key={at}>
					<PassageView
						passage={one}
						isNamed={one.key !== passages[at - 1]?.key}
						picked={picked?.passage === at ? picked : null}
						onPick={(range) =>
							setPicked(range === null ? null : { passage: at, ...range })
						}
					/>
					{/* Here and not below the node, so that the writer sees the words in their paragraph. */}
					{picked?.passage === at && (
						<Chosen
							key={`${picked.passage} ${picked.from} ${picked.to}`}
							words={wordsOf(one, picked)}
							isShown={own === undefined}
							refusals={one.refusals}
							onCite={(span, isQuoted) =>
								onCite(
									{ node: node.value.node, span, refusals: one.refusals },
									isQuoted,
								)
							}
						/>
					)}
				</Fragment>
			))}
		</section>
	);
}

/** One paragraph. The writer picks a sentence, and a second one takes those between them too. */
function PassageView({
	passage,
	isNamed,
	picked,
	onPick,
}: {
	passage: Passage;
	isNamed: boolean;
	picked: { from: number; to: number } | null;
	onPick: (range: { from: number; to: number } | null) => void;
}) {
	const isIn = (at: number) =>
		picked !== null && picked.from <= at && at <= picked.to;
	const pick = (at: number) => {
		if (picked === null) {
			onPick({ from: at, to: at });
		} else if (isIn(at)) {
			onPick(picked.from === picked.to ? null : { from: at, to: at });
		} else {
			onPick({ from: Math.min(at, picked.from), to: Math.max(at, picked.to) });
		}
	};
	return (
		<>
			{isNamed && passage.key !== 'description' && <h4>{passage.key}</h4>}
			<blockquote className="app-passage">
				{passage.pieces.map(({ text, is_sentence }, at) =>
					is_sentence ? (
						<button
							key={at}
							type="button"
							className="app-pick"
							aria-pressed={isIn(at)}
							onClick={() => pick(at)}
						>
							{text}
						</button>
					) : (
						<span key={at} data-picked={isIn(at)}>
							{text}
						</span>
					),
				)}
			</blockquote>
		</>
	);
}

/** The words that the writer picked. They can keep fewer of them, and cannot change them. */
function Chosen({
	words,
	isShown,
	refusals,
	onCite,
}: {
	words: string;
	/** Whether to take the writer here, because they did not pick the words in the node themselves. */
	isShown: boolean;
	refusals: string[];
	onCite: (span: string, isQuoted: boolean) => void;
}) {
	const id = useId();
	const part = useRef<HTMLElement>(null);
	const field = useRef<HTMLTextAreaElement>(null);
	const [span, setSpan] = useState(words);
	const start = useRef(isShown);
	useEffect(() => {
		if (start.current) {
			field.current?.focus({ preventScroll: true });
			// In the middle, the sentence above and the buttons below show too. The panel's end can be below the window.
			part.current?.scrollIntoView?.({ block: 'center' });
		}
	}, []);
	const keep = () => {
		if (field.current !== null) {
			setSpan(
				wholeWords(
					span,
					field.current.selectionStart,
					field.current.selectionEnd,
				),
			);
		}
	};
	return (
		<section ref={part} className="app-part">
			<label htmlFor={id}>
				<h4>The words to cite</h4>
			</label>
			<textarea
				id={id}
				ref={field}
				className="app-words"
				readOnly
				rows={Math.min(8, Math.ceil(span.length / 40) + 1)}
				value={span.split(/\s+/).join(' ')}
			/>
			<div className="ds-row">
				<Button variant="subtle" size="sm" onClick={keep}>
					Keep only what is selected
				</Button>
				{span !== words && (
					<Button variant="subtle" size="sm" onClick={() => setSpan(words)}>
						All the words
					</Button>
				)}
			</div>
			{refusals.length > 0 && (
				<>
					{refusals.map((refusal) => (
						<EvidenceRefusal
							key={refusal}
							label={<PartHeading level={4}>The node refuses</PartHeading>}
						>
							{refusal}
						</EvidenceRefusal>
					))}
					<p>A footnote can answer this. A quotation in the text cannot.</p>
				</>
			)}
			<div className="ds-row">
				<Button size="sm" onClick={() => onCite(span, false)}>
					Cite in a footnote
				</Button>
				<Button variant="ghost" size="sm" onClick={() => onCite(span, true)}>
					Quote in the text
				</Button>
			</div>
		</section>
	);
}

/**
 * The words of `span` that a selection touches. The places count each run of spaces as one, because the field shows it so.
 * With nothing selected, all the words stay.
 */
export function wholeWords(span: string, from: number, to: number): string {
	const words = [...span.matchAll(/\S+/g)];
	let at = 0;
	const kept = words.filter(([word]) => {
		const start = at;
		at += word.length + 1;
		return start < to && from < start + word.length;
	});
	const [first, last] = [kept[0], kept.at(-1)];
	return from >= to || first === undefined || last === undefined
		? span
		: span.slice(first.index, last.index + last[0].length);
}

/** The label of one of the bundle's parts. The part sets it in `strong`, which cannot hold an `h3`. */
export const PartHeading = ({
	level,
	children,
}: {
	level: 3 | 4;
	children: ReactNode;
}) => (
	// oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- HTML allows no `h3` or `h4` in a `strong`.
	<span role="heading" aria-level={level}>
		{children}
	</span>
);

/** A refusal, and the place for the writer's own answer. No model and no page suggests one. */
export function AnswerForm({
	refusal,
	now = '',
	onAnswer,
}: {
	refusal: string;
	/** The answer that the footnote has. */
	now?: string;
	onAnswer: (answer: string) => boolean;
}) {
	const [answer, setAnswer] = useState(now);
	const [state, setState] = useState<'open' | 'given' | 'gone'>('open');
	const isSame = answer.trim() === '' || answer.trim() === now.trim();
	return (
		<form
			className="app-part"
			onSubmit={(event) => {
				event.preventDefault();
				setState(onAnswer(answer) ? 'given' : 'gone');
			}}
		>
			<EvidenceRefusal label={<PartHeading level={3}>Refusal</PartHeading>}>
				{refusal}
			</EvidenceRefusal>
			<Textarea
				label="Your answer"
				helper="Say why your sentence stands although the node says this."
				rows={3}
				value={answer}
				onChange={(event) => {
					setAnswer(event.target.value);
					setState('open');
				}}
			/>
			<div className="ds-row">
				<Button type="submit" size="sm" disabled={isSame || state === 'given'}>
					{now === '' ? 'Answer' : 'Change the answer'}
				</Button>
				{state === 'given' && <Badge>Not saved</Badge>}
			</div>
			{state === 'given' && (
				<output className="app-said">
					The answer is on the page. Save, and yidam checks it.
				</output>
			)}
			{state === 'gone' && (
				<p role="alert">The anchor is no longer on the page.</p>
			)}
		</form>
	);
}
