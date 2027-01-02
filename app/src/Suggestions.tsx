import { useEffect, useId, useRef, useState } from 'react';
import {
	Button,
	Dialog,
	Input,
	Switch,
} from '../../vendor/tsom/design/index.js';
import type { Engine, Project, Setup } from './engine.ts';
import { reasonOf, useLoad } from './load.ts';

/** What came of the last thing that the writer did here. */
interface Said {
	isProblem: boolean;
	text: string;
}

const problem = (error: unknown): Said => ({
	isProblem: true,
	text: `That did not work: ${reasonOf(error)}.`,
});

/** Says what a suggestion sends, and takes the writer's consent and their key. */
export function SuggestionsDialog({
	engine,
	project,
	file,
	onClose,
}: {
	engine: Engine;
	project: Project;
	file: string | null;
	onClose: () => void;
}) {
	const { root } = project;
	const [setup, ask] = useLoad<Setup>();
	const [said, setSaid] = useState<Said | null>(null);
	/** Only one thing at a time. A control that waits stays enabled, because a disabled one loses the writer's place. */
	const isBusy = useRef(false);
	useEffect(() => {
		void ask(() => engine.suggestions(root, file));
	}, [ask, engine, root, file]);

	async function act(
		what: () => Promise<void>,
		done: string,
		waiting?: string,
	) {
		if (isBusy.current) {
			return;
		}
		isBusy.current = true;
		setSaid(waiting === undefined ? null : { isProblem: false, text: waiting });
		try {
			await what();
			setSaid({ isProblem: false, text: done });
		} catch (error) {
			setSaid(problem(error));
		}
		await ask(() => engine.suggestions(root, file), true);
		isBusy.current = false;
	}

	return (
		<Dialog
			open
			onClose={onClose}
			title="Suggestions from a model"
			footer={
				<>
					{/* In the footer, because the writer sees it there however long the notice is. */}
					<output className="app-came">
						{said !== null && (
							<span className={said.isProblem ? 'app-problem' : undefined}>
								<Words>{said.text}</Words>
							</span>
						)}
					</output>
					<Button onClick={onClose}>Done</Button>
				</>
			}
		>
			<div className="ds-stack app-setup">
				{setup.state === 'failed' && (
					<p role="alert" className="app-problem">
						Suggestions cannot be set up. <Words>{setup.reason}</Words>
					</p>
				)}
				{(setup.state === 'none' || setup.state === 'loading') && (
					<p>Reading the settings.</p>
				)}
				{setup.state === 'ready' && (
					<>
						<Consent
							setup={setup.value}
							project={project}
							onAgree={(isAgreed) =>
								void act(
									() => engine.agree(root, isAgreed),
									isAgreed
										? 'Suggestions are allowed in this project, on this computer.'
										: 'Suggestions are not allowed in this project.',
								)
							}
							onLink={(at) =>
								void engine
									.openLink(at)
									.catch((error: unknown) => setSaid(problem(error)))
							}
						/>
						<Key
							setup={setup.value}
							onKeep={(key) =>
								act(() => engine.keepKey(key), 'The key is kept.')
							}
							onTest={() =>
								act(
									() => engine.testKey(),
									'Anthropic takes the key. This does not show whether the account has credit.',
									'Asking Anthropic.',
								)
							}
							onTakeAway={() =>
								act(
									() => engine.takeKeyAway(),
									'tsom no longer has the key. To end it, delete it in the Claude Console.',
								)
							}
						/>
					</>
				)}
			</div>
		</Dialog>
	);
}

function Consent({
	setup,
	project,
	onAgree,
	onLink,
}: {
	setup: Setup;
	project: Project;
	onAgree: (isAgreed: boolean) => void;
	onLink: (at: number) => void;
}) {
	const { notice, is_agreed, is_off, stopped } = setup;
	return (
		<>
			{stopped !== null && (
				<p className="app-stopped">
					{is_off ? (
						<>
							The line <code>suggestions = false</code> in{' '}
							<code>tsom.toml</code> turns suggestions off for everyone who
							opens this project.
						</>
					) : (
						<Words>{stopped}</Words>
					)}
				</p>
			)}
			{notice.says.map((paragraph) => (
				<p key={paragraph}>
					<Words>{paragraph}</Words>
				</p>
			))}
			<div className="ds-row app-links">
				{notice.links.map(({ text }, at) => (
					// Not a link with an address, because the window would leave the app for it.
					<Button
						key={text}
						variant="subtle"
						size="sm"
						onClick={() => onLink(at)}
					>
						{`${text} ↗`}
					</Button>
				))}
			</div>
			<Switch
				label={`Allow suggestions in ${project.name}`}
				checked={is_agreed}
				// A consent that was given before can still be taken back.
				disabled={is_off && !is_agreed}
				onChange={(event) => onAgree(event.target.checked)}
			/>
		</>
	);
}

function Key({
	setup,
	onKeep,
	onTest,
	onTakeAway,
}: {
	setup: Setup;
	onKeep: (key: string) => Promise<void>;
	onTest: () => Promise<void>;
	onTakeAway: () => Promise<void>;
}) {
	const heading = useId();
	const part = useRef<HTMLElement>(null);
	const [key, setKey] = useState('');
	const isEmpty = key.trim() === '';
	// The control that the writer used may be gone, so their place goes to the part that it stood in.
	const stay = () => part.current?.focus();
	return (
		<section
			ref={part}
			tabIndex={-1}
			aria-labelledby={heading}
			className="app-part"
		>
			<h3 id={heading}>Your key</h3>
			{setup.has_key ? (
				<>
					<p>
						tsom has a key. It is kept in {setup.place}, and tsom does not show
						it again.
					</p>
					<div className="ds-row">
						<Button variant="ghost" size="sm" onClick={() => void onTest()}>
							Test the key
						</Button>
						<Button
							variant="ghost"
							size="sm"
							onClick={() => void onTakeAway().then(stay)}
						>
							Take the key away
						</Button>
					</div>
				</>
			) : (
				<form
					className="ds-stack"
					autoComplete="off"
					onSubmit={(event) => {
						event.preventDefault();
						if (!isEmpty) {
							// The page forgets the key before it knows what comes of it.
							setKey('');
							void onKeep(key).then(stay);
						}
					}}
				>
					<p>
						A suggestion needs your own key for the Claude API, from the Claude
						Console. tsom keeps it in {setup.place}, and in no file.
					</p>
					<Input
						label="Key"
						type="password"
						value={key}
						onChange={(event) => setKey(event.target.value)}
					/>
					<div className="ds-row">
						<Button type="submit" variant="ghost" size="sm" disabled={isEmpty}>
							Keep the key
						</Button>
					</div>
				</form>
			)}
		</section>
	);
}

/** The engine's words. What stands between backticks is code. */
export function Words({ children }: { children: string }) {
	return children
		.split('`')
		.map((part, at) => (at % 2 === 1 ? <code key={at}>{part}</code> : part));
}
