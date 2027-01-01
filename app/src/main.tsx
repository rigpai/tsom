import { isTauri } from '@tauri-apps/api/core';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import favicon from '../../vendor/tsom/design/assets/favicon.svg?no-inline';
import { App, Welcome } from './App.tsx';
import './app.css';
import { type Engine, tauriEngine } from './engine.ts';

const icon = document.createElement('link');
icon.rel = 'icon';
icon.href = favicon;
document.head.append(icon);

const root = document.getElementById('root');
if (root === null) {
	throw new Error('index.html has no #root element.');
}

/** In a browser there is no engine. While the app is developed, the recorded project stands in for it. */
async function findEngine(): Promise<Engine | null> {
	if (isTauri()) {
		return tauriEngine;
	}
	return import.meta.env.DEV
		? (await import('./recorded.ts')).recordedEngine
		: null;
}

void findEngine().then((engine) => {
	createRoot(root).render(
		<StrictMode>
			{engine === null ? (
				<Welcome>
					<p>Open the desktop app to read a manuscript.</p>
				</Welcome>
			) : (
				<App engine={engine} />
			)}
		</StrictMode>,
	);
});
