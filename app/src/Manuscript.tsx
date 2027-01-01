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

/** What every part of the page needs to draw a claim. */
interface Reading {
	document: ManuscriptDocument;
	/** `null` when the check gave none for this text. */
	verdicts: Verdict[] | null;
	selected: number | null;
	onSelect: (claim: number) => void;
}

/** The document, with each claim to choose. */
export function Manuscript(reading: Reading) {
	return (
		<article className="ts-manuscript" aria-label="Manuscript">
			{reading.document.blocks.map((block) => (
				<BlockView key={block.start} block={block} reading={reading} />
			))}
		</article>
	);
}

export const idOfClaim = (claim: number) => `claim-${claim}`;
export const idOfBlock = (block: Block) => `line-${block.line}`;

function BlockView({ block, reading }: { block: Block; reading: Reading }) {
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
		case 'heading':
		case 'paragraph':
			return new Set(content.sentences.flatMap((sentence) => sentence.claims));
		case 'quote':
			return new Set(
				content.paragraphs.flat().flatMap((sentence) => sentence.claims),
			);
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
		case 'rule':
		case 'as_is':
			return new Set();
	}
}

function ContentView({ block, reading }: { block: Block; reading: Reading }) {
	const { content } = block;
	switch (content.kind) {
		case 'heading': {
			// The styles of the bundle know a title and a heading. The level still says how deep it is.
			const Tag = `h${content.level}` as 'h1';
			return (
				<Tag
					id={idOfBlock(block)}
					className={content.level === 1 ? 'ds-title' : 'ds-heading'}
					data-level={content.level}
				>
					<Sentences sentences={content.sentences} reading={reading} />
				</Tag>
			);
		}
		case 'paragraph':
			return (
				<p>
					<Sentences sentences={content.sentences} reading={reading} />
				</p>
			);
		case 'quote':
			return (
				<blockquote>
					{content.paragraphs.map((sentences, at) => (
						<p key={at}>
							<Sentences sentences={sentences} reading={reading} />
						</p>
					))}
				</blockquote>
			);
		case 'rule':
			return <hr />;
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
				<>
					<details className="app-footnote">
						<summary>
							Footnote {content.label}
							<NodesOf notes={content.notes} />
						</summary>
						{content.notes.map((note, at) => (
							<NoteView key={at} note={note} reading={reading} />
						))}
					</details>
				</>
			);
		case 'as_is':
			return (
				<>
					<pre className="app-as-is">{content.text.trimEnd()}</pre>
				</>
			);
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

/** The words that one marker supports, back to the marker before it. */
interface Part {
	runs: Run[];
	claim: number | null;
}

function partsOf(sentence: Sentence): Part[] {
	const parts: Part[] = [];
	let runs: Run[] = [];
	for (const run of sentence.runs) {
		const last = parts.at(-1);
		if (
			run.kind === 'marker' &&
			run.claim === null &&
			runs.length === 0 &&
			last
		) {
			// It stands beside the marker before it, and supports the same words.
			last.runs.push(run);
			continue;
		}
		runs.push(run);
		if (run.kind === 'marker' && run.claim !== null) {
			parts.push({ runs, claim: run.claim });
			runs = [];
		}
	}
	if (runs.length > 0) {
		parts.push({ runs, claim: null });
	}
	return parts;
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
