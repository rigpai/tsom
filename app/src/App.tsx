import { type ReactNode, useEffect, useRef, useState } from 'react';
import logo from '../../vendor/tsom/design/assets/logo.svg?no-inline';
import logoDark from '../../vendor/tsom/design/assets/logo-dark.svg?no-inline';
import { Button, Dialog, Toast } from '../../vendor/tsom/design/index.js';
import { useAlone } from './asking.ts';
import { CitePanel, type Citing, type OnAnswer } from './Citing.tsx';
import { Editor, type InHand, type Writing } from './Editor.tsx';
import { EvidencePanel, FindingView, SavedAnchor } from './EvidencePanel.tsx';
import type {
	CheckReport,
	Engine,
	ManuscriptDocument,
	Project,
} from './engine.ts';
import { Guide } from './Guide.tsx';
import { idOfClaim } from './Kept.tsx';
import { type Load, reasonOf, useLoad } from './load.ts';
import { Outline } from './Outline.tsx';
import { SuggestionsDialog } from './Suggestions.tsx';
import { useBarHeight } from './useBarHeight.ts';
import { findingsOfFile, verdictsOf } from './verdicts.ts';
import { useWordings, WordingPart } from './Wording.tsx';

export function App({ engine }: { engine: Engine }) {
	const [project, setProject] = useState<Project | null>(null);
	const [problem, setProblem] = useState<string | null>(null);
	const [file, setFile] = useState<string | null>(null);
	const [selected, setSelected] = useState<number | null>(null);
	const [turn, setTurn] = useState(0);
	const [document, askDocument] = useLoad<ManuscriptDocument>();
	const [report, askReport] = useLoad<CheckReport>();
	const writing = useRef<Writing>(null);
	/** Whether the page holds changes that the file does not. */
	const [isDirty, setDirty] = useState(false);
	const [refusal, setRefusal] = useState<string | null>(null);
	const [citing, setCiting] = useState<Citing | null>(null);
	/** The words to cite, as the page has them now. */
	const [aimed, setAimed] = useState<string | null>(null);
	/** The sentence of the claim in hand, as the page has it now. */
	const [inHand, setInHand] = useState<InHand | null>(null);
	const [isSettingUp, setSettingUp] = useState(false);
	const alone = useAlone();
	const wordings = useWordings({
		engine,
		root: project?.root ?? '',
		file: file ?? '',
		alone,
		onSetUp: () => setSettingUp(true),
	});
	/** What the writer asked for, and would lose their changes by. */
	const [waiting, setWaiting] = useState<(() => void) | null>(null);

	useEffect(() => {
		void engine.holdWindow(isDirty);
	}, [engine, isDirty]);

	/** Saves, and says whether it did. */
	async function save(): Promise<boolean> {
		setRefusal(null);
		try {
			await writing.current?.save();
			return true;
		} catch (error) {
			setRefusal(reasonOf(error));
			return false;
		}
	}

	useEffect(() => {
		const onKey = (event: KeyboardEvent) => {
			if ((event.metaKey || event.ctrlKey) && event.key === 's') {
				event.preventDefault();
				void save();
			}
		};
		window.addEventListener('keydown', onKey);
		return () => window.removeEventListener('keydown', onKey);
	});

	/** Does what the writer asked for, once their changes are saved or given up. */
	function leave(next: () => void) {
		if (isDirty) {
			setRefusal(null);
			setWaiting(() => next);
		} else {
			next();
		}
	}

	function close() {
		setDirty(false);
		setRefusal(null);
		setWaiting(null);
		waiting?.();
	}

	function show(root: string, next: string) {
		setFile(next);
		setSelected(null);
		setCiting(null);
		setInHand(null);
		wordings.forget();
		void askDocument(() => engine.readDocument(root, next));
		window.scrollTo(0, 0);
	}

	async function open() {
		setProblem(null);
		try {
			const folder = await engine.chooseFolder();
			if (folder === null) {
				return;
			}
			const next = await engine.openProject(folder);
			setProject(next);
			void askReport(() => engine.check(next.root));
			const first = next.works.flatMap((work) => work.files)[0];
			if (first === undefined) {
				setFile(null);
				setProblem('The works in tsom.toml name no file that exists.');
			} else {
				show(next.root, first.file);
			}
		} catch (error) {
			setProblem(reasonOf(error));
		}
	}

	/** Reads everything again, because the writer may have changed it in another program. */
	async function checkAgain({ root }: Project) {
		setProblem(null);
		setTurn(turn + 1);
		wordings.forget();
		void askReport(() => engine.check(root), true);
		// What the writer typed stays. A save tells them if the file has changed below it.
		if (file !== null && !isDirty) {
			void askDocument(() => engine.readDocument(root, file), true);
		}
		try {
			setProject(await engine.openProject(root));
		} catch (error) {
			setProblem(reasonOf(error));
		}
	}

	const answer: OnAnswer = (place, words) =>
		writing.current?.answer(place, words) ?? false;

	function select(claim: number) {
		setSelected(claim);
		const place = window.document.getElementById(idOfClaim(claim));
		place?.scrollIntoView({ block: 'nearest' });
	}

	function stepThroughEvidence(claim: number) {
		// Below the manuscript, keep the controls in view as the evidence changes.
		if (window.matchMedia?.('(width < 48rem)').matches) {
			setSelected(claim);
			window.document
				.getElementById('evidence')
				?.scrollIntoView({ block: 'start' });
		} else {
			select(claim);
		}
	}

	if (project === null) {
		return (
			<Welcome>
				<Button onClick={() => void open()}>Open a folder</Button>
				{problem !== null && <Problem>{problem}</Problem>}
			</Welcome>
		);
	}

	const text = document.state === 'ready' ? document.value : null;
	const checked = report.state === 'ready' ? report.value : null;
	const verdicts =
		text !== null && checked !== null ? verdictsOf(checked, text) : null;
	const claims = text?.claims ?? [];
	const cited = inHand?.claims.flatMap((claim) => claims[claim] ?? []) ?? [];
	// With a part of the evidence missing, a warning would mean little.
	const canCheck =
		cited.length > 0 &&
		cited.at(-1) === claims[selected ?? -1] &&
		cited.every(({ anchors, broken }) => anchors.length > 0 && !broken);
	return (
		<div className="ds-page">
			<Masthead>
				<strong title={project.root}>{project.name}</strong>
				<output className="app-status">{statusOf(report)}</output>
				<div className="ds-row app-jump">
					<a href="#documents">Documents</a>
					<a href="#manuscript">Manuscript</a>
					<a href="#evidence">Evidence</a>
				</div>
				<div className="ds-row app-actions">
					<Button
						variant="ghost"
						size="sm"
						disabled={isChecking(report)}
						onClick={() => void checkAgain(project)}
					>
						Check again
					</Button>
					<Button variant="subtle" size="sm" onClick={() => setSettingUp(true)}>
						Suggestions
					</Button>
					<Button
						variant="subtle"
						size="sm"
						onClick={() => leave(() => void open())}
					>
						Open another folder
					</Button>
				</div>
			</Masthead>
			{problem !== null && <Problem>{problem}</Problem>}
			{report.state === 'failed' && (
				<Problem>The check could not run. {report.reason}</Problem>
			)}
			{checked !== null && checked.notes !== '' && (
				<details className="app-notes">
					<summary>yidam also said something</summary>
					<pre>{checked.notes}</pre>
				</details>
			)}
			<main className="ts-workspace">
				<div className="app-page" id="manuscript" tabIndex={-1}>
					{document.state === 'loading' && <p>Reading the document.</p>}
					{document.state === 'failed' && (
						<Problem>The document could not be read. {document.reason}</Problem>
					)}
					{text !== null && checked !== null && (
						<>
							{verdicts === null && !isChecking(report) && (
								<Problem>
									This file is not the one that was checked. Choose “Check
									again”.
								</Problem>
							)}
							{findingsOfFile(checked, text.file).map((finding) => (
								<FindingView
									key={`${finding.check} ${finding.line} ${finding.message}`}
									finding={finding}
								/>
							))}
						</>
					)}
					{text !== null && (
						<Editor
							ref={writing}
							document={text}
							verdicts={verdicts}
							selected={selected}
							onSelect={setSelected}
							isDirty={isDirty}
							onDirty={setDirty}
							onSave={() => void save()}
							onCite={(words) => setCiting({ kind: 'searching', words })}
							onAimed={setAimed}
							onInHand={setInHand}
							write={(version, changes) =>
								engine.save(project.root, text.file, version, changes)
							}
							onSaved={(saved, claim) => {
								setSelected(claim);
								// The evidence panel then shows the new anchor, and what yidam says of it.
								setCiting(afterSave);
								void askDocument(async () => saved, true);
								void askReport(() => engine.check(project.root), true);
							}}
						/>
					)}
				</div>
				{citing === null ? (
					<EvidencePanel
						engine={engine}
						root={project.root}
						claims={claims}
						verdicts={verdicts}
						selected={selected}
						turn={turn}
						onSelect={stepThroughEvidence}
						onAnswer={text?.locked === null ? answer : null}
						wording={
							inHand !== null &&
							canCheck && (
								<WordingPart
									wordings={wordings}
									one={{
										words: inHand.words,
										cited: cited
											.flatMap(({ anchors }) => anchors)
											.map(({ node, span }) => ({ node, span })),
									}}
									isDirty={isDirty}
									canBecome={inHand.canBecome}
									onUse={(softer) => void writing.current?.reword(softer)}
								/>
							)
						}
					/>
				) : (
					<CitePanel
						key={citing.kind}
						engine={engine}
						root={project.root}
						file={file ?? ''}
						citing={citing}
						sentence={aimed}
						alone={alone}
						onSetUp={() => setSettingUp(true)}
						onCite={({ node, span, refusals }, isQuoted) => {
							const place = writing.current?.cite(node, span, isQuoted);
							if (place) {
								const answers = isQuoted ? [] : refusals;
								setCiting({
									kind: 'added',
									place,
									node,
									span,
									refusals: answers,
									open: answers,
									isSaved: false,
								});
							} else {
								setCiting(null);
								setProblem('The sentence that you wanted to cite is gone.');
							}
						}}
						onAnswer={(place, words) => {
							const isThere = answer(place, words);
							if (isThere) {
								setCiting((now) => withAnswer(now, words.refusal));
							}
							return isThere;
						}}
						onClose={() => {
							writing.current?.stopCiting();
							setCiting(null);
						}}
					>
						<SavedAnchor
							verdict={
								verdicts?.[
									text?.claims.findIndex(
										({ label }) =>
											citing.kind === 'added' && label === citing.place.label,
									) ?? -1
								]
							}
							isChecking={isChecking(report)}
						/>
					</CitePanel>
				)}
				<Outline
					project={project}
					document={text}
					file={file}
					report={checked}
					onOpen={(next) => leave(() => show(project.root, next))}
				/>
			</main>
			{refusal !== null && (
				<div className="app-toasts">
					<Toast
						type="error"
						message={`Your changes are not saved. ${refusal}`}
						onDismiss={() => setRefusal(null)}
					/>
				</div>
			)}
			{isSettingUp && (
				<SuggestionsDialog
					engine={engine}
					project={project}
					file={file}
					onClose={() => setSettingUp(false)}
				/>
			)}
			<Dialog
				open={waiting !== null}
				onClose={() => setWaiting(null)}
				title="Save your changes?"
				size="sm"
				footer={
					<>
						<Button variant="ghost" onClick={() => setWaiting(null)}>
							Keep writing
						</Button>
						<Button variant="ghost" onClick={close}>
							Do not save
						</Button>
						<Button
							onClick={() => {
								setWaiting(null);
								void save().then((isSaved) => isSaved && close());
							}}
						>
							Save
						</Button>
					</>
				}
			>
				{titleOf(project, file)} has changes that are not in its file yet.
			</Dialog>
		</div>
	);
}

/** A refusal that still waits for an answer keeps the panel open, with what the writer typed. */
const afterSave = (citing: Citing | null): Citing | null =>
	citing?.kind !== 'added'
		? citing
		: citing.open.length === 0
			? null
			: { ...citing, isSaved: true };

const withAnswer = (citing: Citing | null, refusal: string): Citing | null =>
	citing?.kind === 'added'
		? { ...citing, open: citing.open.filter((one) => one !== refusal) }
		: citing;

const isChecking = (report: Load<CheckReport>) =>
	report.state === 'loading' || (report.state === 'ready' && !!report.isOld);

/** What the list of documents calls a file. */
const titleOf = ({ works }: Project, file: string | null) =>
	works.flatMap(({ files }) => files).find((listed) => listed.file === file)
		?.title ?? 'This document';

function statusOf(report: Load<CheckReport>): string {
	if (isChecking(report)) {
		return 'Checking.';
	}
	switch (report.state) {
		case 'none':
			return '';
		case 'loading':
			return 'Checking.';
		case 'failed':
			return 'No verdict';
		case 'ready': {
			const { claims, failing, yidam } = report.value;
			return failing === 0
				? `All ${claims} claims pass. Checked by yidam ${yidam}.`
				: `${failing} of ${claims} claims fail. Checked by yidam ${yidam}.`;
		}
	}
}

export function Welcome({ children }: { children: ReactNode }) {
	return (
		<div className="ds-page app-welcome">
			<Masthead>
				<a className="app-jump" href="#outline">
					Outline
				</a>
				{children}
			</Masthead>
			<Guide />
		</div>
	);
}

function Masthead({ children }: { children?: ReactNode }) {
	const masthead = useBarHeight<HTMLElement>('--masthead-height');
	return (
		<header ref={masthead} className="ds-masthead ds-sticky">
			<picture>
				<source media="(prefers-color-scheme: dark)" srcSet={logoDark} />
				<img src={logo} alt="tsom" />
			</picture>
			{children}
		</header>
	);
}

function Problem({ children }: { children: ReactNode }) {
	return (
		<p role="alert" className="app-problem">
			{children}
		</p>
	);
}
