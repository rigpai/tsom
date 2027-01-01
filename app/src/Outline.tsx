import type { CheckReport, ManuscriptDocument, Project } from './engine.ts';
import { idOfBlock } from './Manuscript.tsx';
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
	return (
		<nav
			id="documents"
			tabIndex={-1}
			className="ds-stack ts-outline app-outline"
			aria-label="Documents"
		>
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
										aria-current={isOpen || undefined}
										onClick={() => onOpen(listed.file)}
									>
										{listed.title}
										{failing > 0 && (
											<span className="app-count">{failing} failing</span>
										)}
									</button>
									{isOpen && document !== null && (
										<Headings document={document} />
									)}
								</li>
							);
						})}
					</ul>
				</section>
			))}
		</nav>
	);
}

function Headings({ document }: { document: ManuscriptDocument }) {
	const headings = document.blocks.flatMap((block) =>
		block.content.kind === 'heading' && block.content.level > 1
			? [
					{
						id: idOfBlock(block),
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
							onClick={(event) => {
								event.preventDefault();
								window.document.getElementById(id)?.scrollIntoView();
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
