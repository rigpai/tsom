import {
	Fragment,
	type ReactNode,
	useEffect,
	useId,
	useRef,
	useState,
} from 'react';
import {
	Badge,
	Button,
	Card,
	EvidenceAnswer,
	EvidenceFinding,
	EvidenceQuote,
	EvidenceRefusal,
	EvidenceSource,
	FactList,
	StandingMarker,
} from '../../vendor/tsom/design/index.js';
import { AnswerForm, type OnAnswer, PartHeading } from './Citing.tsx';
import { flat } from './citing.ts';
import type {
	Anchor,
	Answer,
	Claim,
	Engine,
	Evidence,
	Finding,
	Verdict,
} from './engine.ts';
import { idOfClaim } from './Kept.tsx';
import { type Load, useLoad } from './load.ts';

interface PanelProps {
	engine: Engine;
	root: string;
	claims: Claim[];
	/** `null` when the check gave none for this text. */
	verdicts: Verdict[] | null;
	selected: number | null;
	/** Changes when the writer asks for the check again, so that the nodes are read again too. */
	turn: number;
	onSelect: (claim: number) => void;
	/** `null` when the writer cannot edit the file. */
	onAnswer: OnAnswer | null;
	/** What a model says of the wording. `null` when it can say nothing of the claim. */
	wording: ReactNode;
}

/** yidam's word for a refusal that a cited paragraph makes and the claim does not answer. */
const UNANSWERED = 'derive-unanswered-refusal';

/** The sentence in hand, beside what it rests on. yidam gives each verdict here, and the page only shows it. */
export function EvidencePanel(props: PanelProps) {
	const heading = useId();
	const { claims, selected, verdicts, onSelect } = props;
	const claim = selected === null ? undefined : claims[selected];
	const verdict = selected === null ? undefined : verdicts?.[selected];
	const last = claims.length - 1;
	const top = useRef<HTMLDivElement>(null);
	// The panel scrolls by itself, and each claim starts at its top.
	useEffect(() => {
		const panel = top.current?.parentElement;
		if (selected !== null && panel) {
			panel.scrollTop = 0;
		}
	}, [selected]);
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
					Evidence
				</h2>
				{claims.length > 0 && (
					<div className="ds-row">
						<Button
							variant="ghost"
							size="sm"
							disabled={selected === null || selected === 0}
							onClick={() => onSelect((selected ?? 0) - 1)}
						>
							Previous
						</Button>
						<Button
							variant="ghost"
							size="sm"
							disabled={selected !== null && selected >= last}
							onClick={() => onSelect(selected === null ? 0 : selected + 1)}
						>
							Next
						</Button>
					</div>
				)}
			</div>
			<div className="ds-stack" aria-live="polite">
				{claim === undefined ? (
					<p>
						{claims.length === 0
							? 'No sentence in this document has an anchor.'
							: 'Choose an underlined sentence to see what it rests on.'}
					</p>
				) : (
					<ClaimEvidence
						key={`${props.turn} ${selected}`}
						{...props}
						claim={claim}
						verdict={verdict}
						place={`Claim ${(selected ?? 0) + 1} of ${claims.length}, line ${claim.line}`}
					/>
				)}
			</div>
		</Card>
	);
}

function ClaimEvidence({
	engine,
	root,
	claim,
	verdict,
	place,
	selected,
	onAnswer,
	wording,
}: PanelProps & {
	claim: Claim;
	verdict: Verdict | undefined;
	place: string;
}) {
	return (
		<>
			<div className="ds-row app-claim-location">
				<p>{place}</p>
				{selected !== null && (
					<a className="app-jump" href={`#${idOfClaim(selected)}`}>
						Back to sentence
					</a>
				)}
			</div>
			{verdict !== undefined && <Standing verdict={verdict} />}
			{verdict?.findings.map((finding, at) => (
				<FindingView key={at} finding={finding} />
			))}
			{wording}
			{claim.anchors.length === 0 && !claim.broken && (
				<p>This claim says that it rests on nothing.</p>
			)}
			{claim.anchors.map((anchor, at) => (
				<AnchorEvidence
					key={at}
					engine={engine}
					root={root}
					anchor={anchor}
					standing={verdict?.standings[at]}
					answers={claim.answers}
					isUnanswered={
						verdict?.findings.some(
							({ check, node }) => check === UNANSWERED && node === anchor.node,
						) ?? false
					}
					isInFlow={claim.label === null}
					onAnswer={onAnswer}
				/>
			))}
			{claim.answers.map((answer) => (
				<AnswerView key={answer.line} answer={answer} onAnswer={onAnswer} />
			))}
		</>
	);
}

/** A refusal that the writer has answered. They can change their own words, and not the node's. */
function AnswerView({
	answer,
	onAnswer,
}: {
	answer: Answer;
	onAnswer: OnAnswer | null;
}) {
	const [isOpen, setOpen] = useState(false);
	const { line, node, refusal } = answer;
	if (isOpen && onAnswer !== null) {
		return (
			<AnswerForm
				refusal={refusal}
				now={answer.answer}
				onAnswer={(now) =>
					onAnswer({ line, label: null }, { node, refusal, answer: now })
				}
			/>
		);
	}
	return (
		<section className="app-part">
			<EvidenceRefusal
				label={<PartHeading level={3}>Refusal</PartHeading>}
				node={node}
			>
				{refusal}
			</EvidenceRefusal>
			<EvidenceAnswer
				label={<PartHeading level={3}>The writer’s answer</PartHeading>}
			>
				{answer.answer}
			</EvidenceAnswer>
			{onAnswer !== null && (
				<div className="ds-row">
					<Button variant="ghost" size="sm" onClick={() => setOpen(true)}>
						Change the answer
					</Button>
				</div>
			)}
		</section>
	);
}

/** How strong the claim is, and where that is enough. */
function Standing({ verdict }: { verdict: Verdict }) {
	return (
		<FactList
			items={[
				{
					label: 'Tier',
					value:
						verdict.tier === null ? (
							'yidam gave none'
						) : (
							<Badge>{verdict.tier}</Badge>
						),
				},
				...verdict.destinations.map(({ destination, reach, admits }) => ({
					label: `${destination} (${reach})`,
					value:
						admits === null
							? 'Not said'
							: admits
								? 'Strong enough'
								: 'Too weak',
				})),
			]}
		/>
	);
}

/** What yidam says of an anchor that the writer has just saved, while they may still be typing an answer. */
export function SavedAnchor({
	verdict,
	isChecking,
}: {
	/** `undefined` when the check gave none for this text. */
	verdict: Verdict | undefined;
	isChecking: boolean;
}) {
	if (verdict === undefined) {
		return (
			<p>The anchor is in the file.{isChecking && ' yidam is checking it.'}</p>
		);
	}
	// The refusal and the place for its answer stand just below, so yidam's long message about them can wait.
	const others = verdict.findings.filter(({ check }) => check !== UNANSWERED);
	const isAsked = others.length < verdict.findings.length;
	return (
		<>
			<p>
				The anchor is in the file.
				{isAsked && ' yidam asks for an answer to the refusal below.'}
				{others.length > 0 && ' yidam found this:'}
				{verdict.findings.length === 0 && ' yidam found nothing wrong.'}
			</p>
			{others.map((finding, at) => (
				<FindingView key={at} finding={finding} />
			))}
		</>
	);
}

/** The bundle's finding looks the same for each severity, so the app tints an error. */
export function FindingView({ finding }: { finding: Finding }) {
	const { severity, finder, check, message } = finding;
	return (
		<div className="app-finding" data-severity={severity}>
			<EvidenceFinding
				label={`${severity.charAt(0).toUpperCase() + severity.slice(1)} from ${finder}`}
				check={check}
			>
				{message}
			</EvidenceFinding>
		</div>
	);
}

function AnchorEvidence({
	engine,
	root,
	anchor,
	standing,
	answers,
	isUnanswered,
	isInFlow,
	onAnswer,
}: {
	engine: Engine;
	root: string;
	anchor: Anchor;
	standing: string | null | undefined;
	answers: Answer[];
	/** Whether yidam asks for an answer to this node. */
	isUnanswered: boolean;
	isInFlow: boolean;
	onAnswer: OnAnswer | null;
}) {
	const [evidence, ask] = useLoad<Evidence>();
	const { node, span } = anchor;
	// A check that runs again says nothing for a while, and the writer may be typing their answer.
	const [isAsked, setAsked] = useState(isUnanswered);
	if (isUnanswered && !isAsked) {
		setAsked(true);
	}
	useEffect(() => {
		void ask(() => engine.evidence(root, node, span));
	}, [ask, engine, root, node, span]);
	const facts = [];
	if (standing !== undefined) {
		facts.push({
			label: 'Standing',
			value:
				standing === null ? (
					'yidam gave none'
				) : (
					<StandingMarker standing={standing} />
				),
		});
	}
	if (anchor.tag !== null) {
		// The file says this, and not yidam. So it does not get the look of a standing.
		facts.push({ label: 'Cited as', value: <Badge>{anchor.tag}</Badge> });
	}
	return (
		<section className="app-part">
			<h3>
				{evidence.state === 'ready' && evidence.value.label !== null
					? evidence.value.label
					: node}
			</h3>
			{/* After a `p`, the bundle greys a quote as it does the text around one. */}
			<div className="app-node">{node}</div>
			<EvidenceQuote>{span}</EvidenceQuote>
			<FactList items={facts} />
			<Around evidence={evidence} span={span} />
			{isAsked &&
				evidence.state === 'ready' &&
				evidence.value.refusals
					.filter(
						(refusal) =>
							!answers.some(
								(answer) =>
									answer.node === node &&
									flat(answer.refusal) === flat(refusal),
							),
					)
					.map((refusal) =>
						isInFlow || onAnswer === null ? (
							<Fragment key={refusal}>
								<EvidenceRefusal
									label={<PartHeading level={4}>The node refuses</PartHeading>}
								>
									{refusal}
								</EvidenceRefusal>
								{isInFlow && (
									<p>
										A quotation in the text has no place for an answer. Cite
										these words in a footnote instead.
									</p>
								)}
							</Fragment>
						) : (
							<AnswerForm
								key={refusal}
								refusal={refusal}
								onAnswer={(answer) =>
									onAnswer(
										{ line: anchor.line, label: null },
										{ node, refusal, answer },
									)
								}
							/>
						),
					)}
		</section>
	);
}

function Around({
	evidence,
	span,
}: {
	evidence: Load<Evidence>;
	span: string;
}) {
	switch (evidence.state) {
		case 'none':
		case 'loading':
			return <p>Reading the node.</p>;
		case 'failed':
			return <p role="alert">The node could not be read. {evidence.reason}</p>;
		case 'ready': {
			const { passage, sources } = evidence.value;
			return (
				<>
					<div>
						<h4>In the node</h4>
						{passage === null ? (
							<p>No paragraph of the node holds these words.</p>
						) : (
							<blockquote className="app-passage">
								<Passage passage={passage} span={span} />
							</blockquote>
						)}
					</div>
					{sources.length > 0 && (
						<EvidenceSource
							label={
								<PartHeading level={4}>Sources that the node names</PartHeading>
							}
						>
							<ul>
								{sources.map((source) => (
									<li key={source}>{source}</li>
								))}
							</ul>
							<p>The passage may rest on only some of them.</p>
						</EvidenceSource>
					)}
				</>
			);
		}
	}
}

/** The node's paragraph, with the quoted words marked. Both wrap their lines where they like. */
function Passage({ passage, span }: { passage: string; span: string }) {
	const [all, words] = [flat(passage), flat(span)];
	const at = all.indexOf(words);
	if (at < 0) {
		return all;
	}
	return (
		<>
			{all.slice(0, at)}
			<mark className="ds-match">{words}</mark>
			{all.slice(at + words.length)}
		</>
	);
}
