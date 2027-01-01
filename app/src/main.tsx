import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import favicon from '../../vendor/tsom/design/assets/favicon.svg?no-inline';
import { App } from './App.tsx';
import './app.css';

const icon = document.createElement('link');
icon.rel = 'icon';
icon.href = favicon;
document.head.append(icon);

const root = document.getElementById('root');
if (root === null) {
	throw new Error('index.html has no #root element.');
}
createRoot(root).render(
	<StrictMode>
		<App />
	</StrictMode>,
);
