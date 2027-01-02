import { useEffect, useId, useRef, useState } from 'react';
import { Button } from '../../vendor/tsom/design/index.js';
import { type Alone, BUSY } from './asking.ts';
import { flat } from './citing.ts';
import type { Checked, Cited, Engine, Warning } from './engine.ts';
import { reasonOf } from './load.ts';
import { Words } from './Suggestions.tsx';

/** What a check is about: the words on the page now, and what they cite. */
export interface ToCheck {
	words: string;
	cited: Cited[];
}

type Came =
	| { kind: 'said'; checked: Checked }
	| { kind: 'failed'; reason: string }
	/** Nothing was asked, because the writer has not agreed or has given no key. */
	| { kind: 'unsent' }
	| { kind: 'busy' };

/** The nodes, each of them once. The quoted words do not change what is sent. */
const nodesOf = ({ cited }: ToCheck) =>
	[...new Set(cited.map(({ node }) => node))].join('\n');
const keyOf = (one: ToCheck) => `${flat(one.words)}\n\n${nodesOf(one)}`;

interface Answers {
	came: Map<string, Came>;
	/** What the model reads now. */
	reading: string | null;
}

export interface Wordings extends Answers {
	check: (one: ToCheck, cents: number | null) => void;
	/** Drops every answer. The nodes or the document are others now. */
	forget: () => void;
}

/** The answers for the open document. They cost the writer money, so they stay until it closes, and in no file. */
export function useWordings({
	engine,
	root,
	file,
	alone,
	onSetUp,
}: {
	engine: Engine;
	root: string;
	file: string;
	alone: Alone;
	/** Opens the notice, the consent and the key. */
	onSetUp: () => void;
}): Wordings {
	const [answers, setAnswers] = useState<Answers>({
		came: new Map(),
		reading: null,
	});
	/** Counts the documents, so that an answer for the one before is dropped. */
	const turn = useRef(0);
	const reading = useRef<string | null>(null);

	async function ask(one: ToCheck, cents: number | null): Promise<Came> {
		const setup = await engine.suggestions(root, file);
		// When the project lets nothing be sent, the engine says why, and no key would change it.
		if (setup.stopped === null && !(setup.is_agreed && setup.has_key)) {
			onSetUp();
			return { kind: 'unsent' };
		}
		const { words, cited } = one;
		return {
			kind: 'said',
			checked: await engine.checkWording(root, file, flat(words), cited, cents),
		};
	}

	async function check(one: ToCheck, cents: number | null) {
		const key = keyOf(one);
		const put = (came: Came) =>
			setAnswers((now) => ({ ...now, came: new Map(now.came).set(key, came) }));
		const isMine = await alone(async () => {
			const mine = turn.current;
			reading.current = key;
			setAnswers((now) => ({ ...now, reading: key }));
			const came = await ask(one, cents).catch(
				(error: unknown): Came => ({ kind: 'failed', reason: reasonOf(error) }),
			);
			reading.current = null;
			setAnswers((now) => ({ ...now, reading: null }));
			if (mine === turn.current) {
				put(came);
			}
		});
		if (!isMine && reading.current !== key) {
			put({ kind: 'busy' });
		}
	}

	return {
		...answers,
		check: (one, cents) => void check(one, cents),
		forget: () => {
			turn.current += 1;
			setAnswers((now) => ({ ...now, came: new Map() }));
		},
	};
}

/** What a model says of the words in hand. It is no verdict, so it looks like none of yidam's findings. */
export function WordingPart({
	wordings,
	one,
	isDirty,
	canBecome,
	onUse,
}: {
	wordings: Wordings;
	one: ToCheck;
	/** Whether the page holds changes that the file does not. */
	isDirty: boolean;
	/** Whether the app can put these words on the page, and lose no footnote and no emphasis. */
	canBecome: (softer: string) => boolean;
	onUse: (softer: string) => void;
}) {
	const heading = useId();
	const part = useRef<HTMLElement>(null);
	/** Whether the writer used a control here that may be gone now. */
	const hasActed = useRef(false);
	/** The last words here that a model was asked about. */
	const [asked, setAsked] = useState<string | null>(null);
	const key = keyOf(one);
	const came = wordings.came.get(key);
	const isReading = wordings.reading === key;
	const checked = came?.kind === 'said' ? came.checked : null;
	const answer = checked?.kind === 'answer' ? checked : null;
	const cents = checked?.kind === 'costs' ? checked.cents : null;
	if ((answer !== null || isReading) && asked !== key) {
		setAsked(key);
	}
	// The control that the writer used may be gone, so their place goes to the part that it stood in.
	useEffect(() => {
		const at = document.activeElement;
		if (hasActed.current && !isReading && !part.current?.contains(at)) {
			hasActed.current = false;
			if (at === document.body) {
				part.current?.focus({ preventScroll: true });
			}
		}
	});
	return (
		<section
			ref={part}
			tabIndex={-1}
			aria-labelledby={heading}
			className="app-part app-wording"
		>
			<h3 id={heading}>Wording</h3>
			{/* With an answer on the screen it is gone, so that nobody pays twice for the same words. */}
			{answer === null && (
				<div className="ds-row">
					<Button
						variant="ghost"
						size="sm"
						onClick={() => {
							hasActed.current = true;
							wordings.check(one, cents);
						}}
					>
						{cents === null
							? 'Check the wording'
							: `Check for about ${inCents(cents)}`}
					</Button>
				</div>
			)}
			{came?.kind === 'failed' && !isReading ? (
				<p role="alert" className="app-problem">
					<Words>{`${came.reason.charAt(0).toUpperCase()}${came.reason.slice(1)}.`}</Words>
				</p>
			) : (
				<p>{isReading ? 'The model is reading.' : says()}</p>
			)}
			{answer !== null && (
				<>
					{answer.warning !== null && (
						<WarningView
							warning={answer.warning}
							words={flat(one.words)}
							canBecome={canBecome}
							onUse={(softer) => {
								hasActed.current = true;
								onUse(softer);
							}}
						/>
					)}
					<p className="app-reason">
						This is a model’s opinion. yidam does not check the wording.
					</p>
				</>
			)}
		</section>
	);

	function says(): string {
		if (answer !== null) {
			return answer.warning === null
				? 'The model found no words that go too far.'
				: 'The model thinks that the marked words say more than the cited nodes.';
		}
		if (cents !== null) {
			return `The cited nodes are long. This check costs about ${inCents(cents)}. Nothing was sent.`;
		}
		if (came?.kind === 'unsent') {
			return 'Nothing was sent. Once you have agreed and given a key, choose Check the wording again.';
		}
		if (came?.kind === 'busy') {
			return BUSY;
		}
		if (isSofter(wordings.came, one)) {
			return `These are the model’s words now.${isDirty ? ' They are not in the file until you save.' : ''} Undo takes them back.`;
		}
		return asked === null || asked === key
			? 'Ask a model whether the sentence says more than the nodes that it cites.'
			: 'The sentence has changed since. Choose Check the wording again.';
	}
}

const inCents = (cents: number) => `${cents} cent${cents === 1 ? '' : 's'}`;

/** Whether the words on the page are those that a warning offered for them. */
const isSofter = (came: Map<string, Came>, one: ToCheck): boolean =>
	[...came].some(
		([key, said]) =>
			said.kind === 'said' &&
			said.checked.kind === 'answer' &&
			said.checked.warning?.softer === flat(one.words) &&
			key.endsWith(`\n\n${nodesOf(one)}`),
	);

function WarningView({
	warning,
	words,
	canBecome,
	onUse,
}: {
	warning: Warning;
	words: string;
	canBecome: (softer: string) => boolean;
	onUse: (softer: string) => void;
}) {
	const { reason, softer } = warning;
	return (
		<>
			<blockquote className="app-aimed">
				{marked(words, warning.words).map(({ text, isStrong }, at) =>
					isStrong ? (
						<mark key={at} className="app-too-strong">
							{text}
						</mark>
					) : (
						text
					),
				)}
			</blockquote>
			{/* A screen reader may not say what is marked. */}
			<p className="app-hidden">
				Marked: {warning.words.map((one) => `“${one}”`).join(', ')}.
			</p>
			<p>The model’s reason: {reason}</p>
			{softer !== null && (
				<>
					<p>The model’s softer sentence:</p>
					<blockquote className="app-aimed">{softer}</blockquote>
					{canBecome(softer) ? (
						<div className="ds-row">
							<Button variant="ghost" size="sm" onClick={() => onUse(softer)}>
								Use the softer sentence
							</Button>
						</div>
					) : (
						<p>
							Change these words by hand. A footnote, a link or emphasis stands
							among them, and the app does not guess where it goes.
						</p>
					)}
				</>
			)}
		</>
	);
}

/** The sentence in pieces. Words that stand in it twice are marked twice, because the model names no place. */
export function marked(
	sentence: string,
	words: string[],
): { text: string; isStrong: boolean }[] {
	const isStrong = Array.from({ length: sentence.length }, () => false);
	for (const stretch of words) {
		let at = stretch === '' ? -1 : sentence.indexOf(stretch);
		while (at >= 0) {
			isStrong.fill(true, at, at + stretch.length);
			at = sentence.indexOf(stretch, at + 1);
		}
	}
	const pieces: { text: string; isStrong: boolean }[] = [];
	for (let at = 0; at < sentence.length; at += 1) {
		const last = pieces.at(-1);
		const now = isStrong[at] === true;
		if (last?.isStrong === now) {
			last.text += sentence[at];
		} else {
			pieces.push({ text: sentence[at] ?? '', isStrong: now });
		}
	}
	return pieces;
}
