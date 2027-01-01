import { invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import logo from '../../vendor/tsom/design/assets/logo.svg?no-inline';
import logoDark from '../../vendor/tsom/design/assets/logo-dark.svg?no-inline';

type Engine =
	| { state: 'browser' }
	| { state: 'loading' }
	| { state: 'ready'; version: string }
	| { state: 'failed'; reason: string };

/** Asks the engine for its version, through the app's one command. */
async function readEngine(): Promise<Engine> {
	if (!isTauri()) {
		return { state: 'browser' };
	}
	try {
		return {
			state: 'ready',
			version: await invoke<string>('engine_version'),
		};
	} catch (error) {
		return {
			state: 'failed',
			reason: `The engine did not answer. ${String(error)}`,
		};
	}
}

const sections = [
	{
		id: 'start',
		title: 'Start a manuscript',
		body: (
			<>
				<p>
					Run this once in your corpus repository. Replace <code>platform</code>{' '}
					with the name of your manuscript folder.
				</p>
				<pre>
					<code>tsom init platform</code>
				</pre>
			</>
		),
	},
	{
		id: 'anchor',
		title: 'Cite a node',
		body: (
			<p>
				Write a sentence in Markdown. Add a footnote with an anchor that names
				the node and quotes its exact words.{' '}
				<a href="#example">See an example</a>.
			</p>
		),
	},
	{
		id: 'check',
		title: 'Check citations',
		body: (
			<>
				<p>
					Run the check from the corpus repository. yidam gives the verdict.
					Each finding names a file and line.
				</p>
				<pre>
					<code>tsom check</code>
				</pre>
			</>
		),
	},
];

function Outline() {
	const [hash, setHash] = useState(window.location.hash);
	const current = hash === '#example' ? '#anchor' : hash;
	useEffect(() => {
		const update = () => setHash(window.location.hash);
		window.addEventListener('hashchange', update);
		return () => window.removeEventListener('hashchange', update);
	}, []);
	return (
		<nav
			id="outline"
			className="ds-stack ts-outline"
			aria-label="Outline"
			tabIndex={-1}
		>
			<h2 className="ds-heading">Outline</h2>
			{sections.map(({ id, title }) => (
				<a
					key={id}
					href={`#${id}`}
					aria-current={current === `#${id}` ? 'location' : undefined}
				>
					{title}
				</a>
			))}
		</nav>
	);
}

function Guide() {
	return (
		<article id="guide" className="ts-manuscript" tabIndex={-1}>
			<h1 className="ds-title">Getting started</h1>
			<p>
				A manuscript draws on a corpus of linked notes. While the desktop editor
				is in development, use the <code>tsom</code> command to check your
				citations.
			</p>
			{sections.map(({ id, title, body }) => (
				<section key={id}>
					<h2 id={id} className="ds-heading" tabIndex={-1}>
						{title}
					</h2>
					{body}
				</section>
			))}
		</article>
	);
}

/** The example in the README. It has no live corpus or verdict. */
function Example() {
	const sentence = 'The legislature sets the framework.';
	const node = 'actor/ohio-general-assembly';
	const quote = 'It is the actor that sets the property tax framework';
	const markdown = `${sentence}[^framework]

[^framework]: cite: ${node} [inference]
    > ${quote}`;

	return (
		<aside
			id="example"
			className="ts-evidence ds-stack example"
			aria-labelledby="example-title"
			tabIndex={-1}
		>
			<h2 id="example-title" className="ds-heading">
				Example citation
			</h2>
			<div>
				<strong>Manuscript</strong>
				<blockquote>{sentence}</blockquote>
			</div>
			<div>
				<strong>Anchored passage</strong>
				<p>{node}</p>
			</div>
			<blockquote className="ts-quote">{quote}</blockquote>
			<details>
				<summary>Markdown footnote</summary>
				<pre>
					<code>{markdown}</code>
				</pre>
			</details>
			<a href="#anchor">Back to “Cite a node”</a>
		</aside>
	);
}

export function App() {
	const [engine, setEngine] = useState<Engine>({ state: 'loading' });

	useEffect(() => {
		let current = true;
		void readEngine().then((next) => {
			if (current) {
				setEngine(next);
			}
		});
		return () => {
			current = false;
		};
	}, []);

	return (
		<div className="ds-page">
			<header className="ds-masthead">
				<a href="#guide" aria-label="tsom guide">
					<picture>
						<source media="(prefers-color-scheme: dark)" srcSet={logoDark} />
						<img src={logo} alt="tsom" />
					</picture>
				</a>
				<span>Desktop preview</span>
				<a className="jump" href="#outline">
					Outline
				</a>
				<EngineLine engine={engine} />
			</header>
			<main className="ts-workspace">
				<Outline />
				<Guide />
				<Example />
			</main>
		</div>
	);
}

function EngineLine({ engine }: { engine: Engine }) {
	switch (engine.state) {
		case 'browser':
			return <p>Open the desktop app to use the engine.</p>;
		case 'loading':
			return <output>Asking the engine for its version.</output>;
		case 'ready':
			return (
				<output>
					Engine version <code>{engine.version}</code>
				</output>
			);
		case 'failed':
			return <p role="alert">{engine.reason}</p>;
	}
}
