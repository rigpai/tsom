import type { ReactNode } from 'react';
import type {
	Anchor,
	Block,
	Content,
	ManuscriptDocument,
	Mark,
	Note,
	Run,
	Sentence,
	Verdict,
} from './engine.ts';
import { partsOf } from './page.ts';

/** What every part of the page needs to draw a claim. */
export interface Reading {
	document: ManuscriptDocument;
	/** `null` when the check gave none for this text. */
	verdicts: Verdict[] | null;
	selected: number | null;
	onSelect: (claim: number) => void;
}

export const idOfClaim = (claim: number) => `claim-${claim}`;
export const idOfLine = (line: number) => `line-${line}`;

/** A block that the writer cannot edit: an anchor in the flow, a footnote, or a part shown as it is in the file. */
export function KeptBlock({
	block,
	reading,
}: {
	block: Block;
	reading: Reading;
}) {
	const placed = claimsIn(block.content, block.claims);
	return (
		<>
			<StatedClaims
				claims={block.claims.filter((claim) => !placed.has(claim))}
				reading={reading}
			/>
			<ContentView block={block} reading={reading} />
		</>
	);
}

/** The claims that the block shows at their own words. */
function claimsIn(content: Content, claims: number[]): Set<number> {
	switch (content.kind) {
		case 'footnote':
			return new Set(
				content.notes.flatMap((note) =>
					note.kind === 'paragraph'
						? note.sentences.flatMap((sentence) => sentence.claims)
						: [],
				),
			);
		case 'anchor':
			return new Set(claims.slice(0, 1));
		default:
			return new Set();
	}
}

function ContentView({ block, reading }: { block: Block; reading: Reading }) {
	const { content } = block;
	switch (content.kind) {
		case 'anchor':
			return (
				<AnchorInFlow
					anchor={content}
					claim={block.claims[0]}
					reading={reading}
				/>
			);
		case 'footnote':
			return (
				<details className="app-footnote">
					<summary>
						Footnote {content.label}
						<NodesOf notes={content.notes} />
					</summary>
					{content.notes.map((note, at) => (
						<NoteView key={at} note={note} reading={reading} />
					))}
				</details>
			);
		case 'as_is':
			return <pre className="app-as-is">{content.text.trimEnd()}</pre>;
		default:
			// The editor shows every other block by itself.
			return null;
	}
}

/** The claims that a file states by themselves, and not in a sentence of its prose. */
function StatedClaims({
	claims,
	reading,
}: {
	claims: number[];
	reading: Reading;
}) {
	return claims.map((claim) => (
		<p key={claim}>
			<ClaimLink claim={claim} reading={reading}>
				{reading.document.claims[claim]?.text || 'A claim with no words'}
			</ClaimLink>
		</p>
	));
}

function AnchorInFlow({
	anchor,
	claim,
	reading,
}: {
	anchor: Anchor;
	claim: number | undefined;
	reading: Reading;
}) {
	return (
		<figure className="app-anchor">
			<blockquote>
				{claim === undefined ? (
					anchor.span
				) : (
					<ClaimLink claim={claim} reading={reading}>
						{anchor.span}
					</ClaimLink>
				)}
			</blockquote>
			<figcaption>{anchor.node}</figcaption>
		</figure>
	);
}

/** One claim of the page. It says that the check failed it, and never why: the panel does. */
function ClaimLink({
	claim,
	reading,
	isRead = false,
	children,
}: {
	claim: number;
	reading: Reading;
	/** Whether the claim in hand also rests on these words. */
	isRead?: boolean;
	children: ReactNode;
}) {
	const isSelected = reading.selected === claim;
	return (
		<>
			<a
				id={idOfClaim(claim)}
				href={`#${idOfClaim(claim)}`}
				className="app-claim"
				aria-current={isSelected || undefined}
				data-read={isSelected || isRead}
				onClick={(event) => {
					event.preventDefault();
					reading.onSelect(claim);
				}}
			>
				{children}
			</a>
			{reading.verdicts?.[claim]?.failed === true && (
				<span className="app-failed" title="The check failed this claim">
					<span aria-hidden="true">!</span>
					<span className="app-hidden"> The check failed this claim. </span>
				</span>
			)}
		</>
	);
}

function Sentences({
	sentences,
	reading,
}: {
	sentences: Sentence[];
	reading: Reading;
}) {
	return sentences.map((sentence, at) => (
		<SentenceView key={at} sentence={sentence} reading={reading} />
	));
}

function SentenceView({
	sentence,
	reading,
}: {
	sentence: Sentence;
	reading: Reading;
}) {
	const parts = partsOf(sentence);
	// A later marker supports all the words before it in the sentence.
	const inHand = parts.findIndex(
		(part) => part.claim !== null && part.claim === reading.selected,
	);
	return parts.map((part, at) => {
		const runs = part.runs.map((run, place) => (
			<RunView key={place} run={run} />
		));
		return part.claim === null ? (
			runs
		) : (
			<ClaimLink
				key={part.claim}
				claim={part.claim}
				reading={reading}
				isRead={at < inHand}
			>
				{runs}
			</ClaimLink>
		);
	});
}

function RunView({ run }: { run: Run }) {
	switch (run.kind) {
		case 'words':
			return marked(run.text, run.marks);
		case 'code':
			return marked(<code>{run.text}</code>, run.marks);
		case 'marker':
			return (
				<sup data-undefined={!run.is_defined || undefined}>{run.label}</sup>
			);
		case 'break':
			return <br />;
		case 'html':
			return <code>{run.text}</code>;
	}
}

function marked(words: ReactNode, marks: Mark[]): ReactNode {
	return marks.reduceRight((inner, mark) => {
		switch (mark.kind) {
			case 'strong':
				return <strong>{inner}</strong>;
			case 'emphasis':
				return <em>{inner}</em>;
			case 'strikethrough':
				return <s>{inner}</s>;
			case 'link':
				// The app's page opens nothing from elsewhere, so the address is only shown.
				return (
					<span className="app-address" title={mark.href}>
						{inner}
					</span>
				);
		}
		return inner;
	}, words);
}

function NodesOf({ notes }: { notes: Note[] }) {
	const nodes = notes.flatMap((note) =>
		note.kind === 'anchor' ? [note.node] : [],
	);
	return nodes.length === 0 ? null : <> · {[...new Set(nodes)].join(', ')}</>;
}

function NoteView({ note, reading }: { note: Note; reading: Reading }) {
	switch (note.kind) {
		case 'anchor':
			return (
				<figure>
					<blockquote>{note.span}</blockquote>
					<figcaption>{note.node}</figcaption>
				</figure>
			);
		case 'answer':
			return (
				<>
					<p>Refusal:</p>
					<blockquote>{note.refusal}</blockquote>
					<p>Answer: {note.answer}</p>
				</>
			);
		case 'paragraph':
			return (
				<p>
					<Sentences sentences={note.sentences} reading={reading} />
				</p>
			);
		case 'as_is':
			return <pre className="app-as-is">{note.text}</pre>;
	}
}
