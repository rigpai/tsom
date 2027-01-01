import { invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import logo from '../../vendor/tsom/design/assets/logo.svg?no-inline';
import logoDark from '../../vendor/tsom/design/assets/logo-dark.svg?no-inline';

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
		return {
			state: 'failed',
			reason: `The engine did not answer. ${String(error)}`,
		};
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
		<main className="ds-page">
			<header className="ds-masthead">
				<picture>
					<source media="(prefers-color-scheme: dark)" srcSet={logoDark} />
					<img src={logo} alt="tsom" />
				</picture>
				<span>Desktop preview</span>
			</header>
			<div className="ds-stack ds-sections">
				<div>
					<h1 className="ds-title">Manuscripts and citations</h1>
					<p className="ds-description">
						Use the <code>tsom</code> command to start a manuscript and check
						its citations against a yidam corpus. The desktop editor is in
						development.
					</p>
				</div>
				<EngineLine engine={engine} />
			</div>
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
			return <p role="alert">{engine.reason}</p>;
	}
}
