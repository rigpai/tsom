import { useEffect, useState } from 'react';

export function Guide() {
	return (
		<main className="ts-workspace app-guide">
			<Outline />
			<Instructions />
			<Example />
		</main>
	);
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
				Write a sentence and choose Cite. Pick a node and its exact words, and
				the app adds a footnote that holds them.{' '}
				<a href="#example">See how the file keeps it</a>.
			</p>
		),
	},
	{
		id: 'check',
		title: 'Check citations',
		body: (
			<>
				<p>
					The app checks citations when you open a folder. Choose “Check again”
					after changing a file, or run this command in the corpus repository.
					yidam gives the verdict.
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

function Instructions() {
	return (
		<article id="guide" className="ts-manuscript" tabIndex={-1}>
			<h1 className="ds-title">Getting started</h1>
			<p>
				Open a yidam corpus folder to read a manuscript beside its sources. The
				file <code>tsom.toml</code> lists the works you can open. Use the{' '}
				<code>tsom</code> command to set up a new manuscript.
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
