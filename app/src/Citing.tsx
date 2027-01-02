import { type ReactNode, useEffect, useId, useRef, useState } from 'react';
import {
	Badge,
	Button,
	Card,
	EvidenceQuote,
	EvidenceRefusal,
	SearchField,
	SearchResults,
	Textarea,
} from '../../vendor/tsom/design/index.js';
import type { Place } from './citing.ts';
import type { Engine, NodeText, Passage, Search } from './engine.ts';
import { type Load, useLoad } from './load.ts';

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
	citing,
	onCite,
	onAnswer,
	onClose,
	children,
}: {
	engine: Engine;
	root: string;
	citing: Citing;
	onCite: (chosen: Chosen, isQuoted: boolean) => void;
	onAnswer: OnAnswer;
	onClose: () => void;
	/** What the check says of the anchor, once it is in the file. */
	children?: ReactNode;
}) {
	const heading = useId();
	const isSearching = citing.kind === 'searching';
	const top = useRef<HTMLDivElement>(null);
	// The writer asked for this panel, so their place goes with them.
	useEffect(() => {
		top.current?.focus({ preventScroll: true });
		top.current?.scrollIntoView?.({ block: 'nearest' });
	}, []);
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
					words={citing.words}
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

function Finder({
	engine,
	root,
	words,
	onCite,
}: {
	engine: Engine;
	root: string;
	words: string;
	onCite: (chosen: Chosen, isQuoted: boolean) => void;
}) {
	const [query, setQuery] = useState(words);
	const [found, ask, clearResults] = useLoad<Search>();
	const [node, askNode, closeNode] = useLoad<NodeText>();
	useEffect(() => {
		void ask(() => engine.search(root, words));
	}, [ask, engine, root, words]);
	return (
		<>
			<blockquote className="app-aimed">{words}</blockquote>
			<SearchField
				label="Search the corpus"
				value={query}
				busy={found.state === 'loading'}
				onChange={(value) => {
					setQuery(value);
					closeNode();
					clearResults();
				}}
				onSearch={(asked) => {
					closeNode();
					void ask(() => engine.search(root, asked));
				}}
			/>
			{node.state !== 'none' ? (
				<>
					<div className="ds-row">
						<Button variant="subtle" size="sm" onClick={closeNode}>
							Back to the results
						</Button>
					</div>
					<NodeView node={node} onCite={onCite} />
				</>
			) : (
				<Results
					found={found}
					onRetry={() => void ask(() => engine.search(root, query.trim()))}
					onOpen={(hit) => {
						void askNode(() => engine.readNode(root, hit));
					}}
				/>
			)}
		</>
	);
}

function Results({
	found,
	onRetry,
	onOpen,
}: {
	found: Load<Search>;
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
					onRetry={onRetry}
					message={`The search could not run. ${found.reason}`}
				/>
			);
		case 'ready': {
			const { hits, absence, by_words } = found.value;
			if (hits.length === 0) {
				return (
					<SearchResults
						state="empty"
						message={`yidam found nothing. ${absence ?? ''}`}
					/>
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
								<button type="button" onClick={() => onOpen(node)}>
									<strong>{label}</strong>
									<span className="app-node">{node}</span>
									<span className="app-snippet">{snippet}</span>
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

function NodeView({
	node,
	onCite,
}: {
	node: Load<NodeText>;
	onCite: (chosen: Chosen, isQuoted: boolean) => void;
}) {
	const [picked, setPicked] = useState<Picked | null>(null);
	if (node.state === 'failed') {
		return <p role="alert">The node could not be read. {node.reason}</p>;
	}
	if (node.state !== 'ready') {
		return <output className="app-said">Reading the node.</output>;
	}
	const { passages, label } = node.value;
	const passage = picked === null ? undefined : passages[picked.passage];
	return (
		<section className="app-part">
			<h3>{label ?? node.value.node}</h3>
			<p className="app-node">{node.value.node}</p>
			<p>
				{passages.length === 0
					? 'This node has no words to quote.'
					: 'Pick one sentence, or some that stand side by side.'}
			</p>
			{passages.map((one, at) => (
				<PassageView
					key={at}
					passage={one}
					isNamed={one.key !== passages[at - 1]?.key}
					picked={picked?.passage === at ? picked : null}
					onPick={(range) =>
						setPicked(range === null ? null : { passage: at, ...range })
					}
				/>
			))}
			{picked !== null && passage !== undefined && (
				<Chosen
					key={`${picked.passage} ${picked.from} ${picked.to}`}
					words={passage.pieces
						.slice(picked.from, picked.to + 1)
						.map(({ text }) => text)
						.join('')}
					refusals={passage.refusals}
					onCite={(span, isQuoted) =>
						onCite(
							{ node: node.value.node, span, refusals: passage.refusals },
							isQuoted,
						)
					}
				/>
			)}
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
	refusals,
	onCite,
}: {
	words: string;
	refusals: string[];
	onCite: (span: string, isQuoted: boolean) => void;
}) {
	const id = useId();
	const field = useRef<HTMLTextAreaElement>(null);
	const [span, setSpan] = useState(words);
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
		<section className="app-part">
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
