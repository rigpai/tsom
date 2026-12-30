import { invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';

type Engine =
	| { state: 'loading' }
	| { state: 'ready'; version: string }
	| { state: 'failed'; reason: string };

/** Asks the engine for its version, through the app's one command. */
async function readEngine(): Promise<Engine> {
	if (!isTauri()) {
		return {
			state: 'failed',
			reason: 'This page has no engine in a browser. Open the tsom app.',
		};
	}
	try {
		return {
			state: 'ready',
			version: await invoke<string>('engine_version'),
		};
	} catch (error) {
		return { state: 'failed', reason: String(error) };
	}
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
		<main>
			<h1>tsom</h1>
			<p>tsom is at the design stage. Nothing works yet.</p>
			<EngineLine engine={engine} />
		</main>
	);
}

function EngineLine({ engine }: { engine: Engine }) {
	switch (engine.state) {
		case 'loading':
			return <p>Asking the engine for its version.</p>;
		case 'ready':
			return (
				<p>
					Engine version <code>{engine.version}</code>
				</p>
			);
		case 'failed':
			return <p role="alert">The engine did not answer. {engine.reason}</p>;
	}
}
