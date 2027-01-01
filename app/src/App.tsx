import { type ReactNode, useState } from 'react';
import logo from '../../vendor/tsom/design/assets/logo.svg?no-inline';
import logoDark from '../../vendor/tsom/design/assets/logo-dark.svg?no-inline';
import { Button } from '../../vendor/tsom/design/index.js';
import { EvidencePanel, FindingView } from './EvidencePanel.tsx';
import type {
	CheckReport,
	Engine,
	ManuscriptDocument,
	Project,
} from './engine.ts';
import { Guide } from './Guide.tsx';
import { type Load, reasonOf, useLoad } from './load.ts';
import { idOfClaim, Manuscript } from './Manuscript.tsx';
import { Outline } from './Outline.tsx';
import { findingsOfFile, verdictsOf } from './verdicts.ts';

export function App({ engine }: { engine: Engine }) {
	const [project, setProject] = useState<Project | null>(null);
	const [problem, setProblem] = useState<string | null>(null);
	const [file, setFile] = useState<string | null>(null);
	const [selected, setSelected] = useState<number | null>(null);
	const [turn, setTurn] = useState(0);
	const [document, askDocument] = useLoad<ManuscriptDocument>();
	const [report, askReport] = useLoad<CheckReport>();

	function show(root: string, next: string) {
		setFile(next);
		setSelected(null);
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
		void askReport(() => engine.check(root));
		if (file !== null) {
			void askDocument(() => engine.readDocument(root, file), true);
		}
		try {
			setProject(await engine.openProject(root));
		} catch (error) {
			setProblem(reasonOf(error));
		}
	}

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
				<div className="ds-row">
					<Button
						variant="ghost"
						size="sm"
						disabled={report.state === 'loading'}
						onClick={() => void checkAgain(project)}
					>
						Check again
					</Button>
					<Button variant="subtle" size="sm" onClick={() => void open()}>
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
							{verdicts === null && (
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
						<Manuscript
							document={text}
							verdicts={verdicts}
							selected={selected}
							onSelect={select}
						/>
					)}
				</div>
				<EvidencePanel
					engine={engine}
					root={project.root}
					claims={text?.claims ?? []}
					verdicts={verdicts}
					selected={selected}
					turn={turn}
					onSelect={stepThroughEvidence}
				/>
				<Outline
					project={project}
					document={text}
					file={file}
					report={checked}
					onOpen={(next) => show(project.root, next)}
				/>
			</main>
		</div>
	);
}

function statusOf(report: Load<CheckReport>): string {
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
	return (
		<header className="ds-masthead">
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
