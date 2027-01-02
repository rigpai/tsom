import { type KeyboardEvent, useRef, useState } from 'react';
import type { CheckReport, ManuscriptDocument, Project } from './engine.ts';
import { idOfLine } from './Kept.tsx';
import { failingIn } from './verdicts.ts';

/** The documents of each work, and the headings of the one that is open. */
export function Outline({
	project,
	document,
	file,
	report,
	onOpen,
}: {
	project: Project;
	document: ManuscriptDocument | null;
	file: string | null;
	report: CheckReport | null;
	onOpen: (file: string) => void;
}) {
	const [expanded, setExpanded] = useState(false);
	const toggle = useRef<HTMLButtonElement>(null);
	function collapse() {
		if (expanded) {
			toggle.current?.focus({ preventScroll: true });
			setExpanded(false);
		}
	}
	function onKeyDown(event: KeyboardEvent) {
		if (event.key === 'Escape') collapse();
	}
	return (
		<nav
			id="documents"
			tabIndex={-1}
			className="ds-stack ts-outline app-outline"
			aria-label="Documents"
		>
			<button
				type="button"
				ref={toggle}
				onKeyDown={onKeyDown}
				className="app-documents-toggle"
				aria-expanded={expanded}
				aria-controls="document-list"
				onClick={() => setExpanded(!expanded)}
			>
				Documents
				<span className="app-node">{file}</span>
			</button>
			<div id="document-list" className="ds-stack">
				{project.works.map((work) => (
					<section key={work.name}>
						<h2>{work.name}</h2>
						{work.files.length === 0 && <p>No files.</p>}
						<ul>
							{work.files.map((listed) => {
								const failing =
									report === null ? 0 : failingIn(report, listed.file);
								const isOpen = listed.file === file;
								return (
									<li key={listed.file}>
										<button
											type="button"
											title={listed.file}
											onKeyDown={onKeyDown}
											aria-current={isOpen || undefined}
											onClick={() => {
												collapse();
												onOpen(listed.file);
											}}
										>
											<span className={isOpen ? 'ds-current' : undefined}>
												{listed.title}
											</span>
											{failing > 0 && (
												<span className="app-count">{failing} failing</span>
											)}
										</button>
										{isOpen && document !== null && (
											<Headings
												document={document}
												onJump={collapse}
												onKeyDown={onKeyDown}
											/>
										)}
									</li>
								);
							})}
						</ul>
					</section>
				))}
			</div>
		</nav>
	);
}

function Headings({
	document,
	onJump,
	onKeyDown,
}: {
	document: ManuscriptDocument;
	onJump: () => void;
	onKeyDown: (event: KeyboardEvent) => void;
}) {
	const headings = document.blocks.flatMap((block) =>
		block.content.kind === 'heading' && block.content.level > 1
			? [
					{
						id: idOfLine(block.line),
						level: block.content.level,
						words: block.content.sentences
							.flatMap((sentence) => sentence.runs)
							.map((run) =>
								run.kind === 'words' || run.kind === 'code' ? run.text : '',
							)
							.join(''),
					},
				]
			: [],
	);
	return (
		headings.length > 0 && (
			<ul className="app-headings">
				{headings.map(({ id, level, words }) => (
					<li key={id} data-level={level}>
						<a
							href={`#${id}`}
							onKeyDown={onKeyDown}
							onClick={(event) => {
								event.preventDefault();
								onJump();
								requestAnimationFrame(() =>
									window.document.getElementById(id)?.scrollIntoView(),
								);
							}}
						>
							{words}
						</a>
					</li>
				))}
			</ul>
		)
	);
}
