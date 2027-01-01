import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

// These settings follow Tauri's guide for Vite: https://tauri.app/start/frontend/vite/
export default defineConfig({
	plugins: [react()],
	// The vendored components stand outside this folder, and take the page's own React.
	resolve: { dedupe: ['react', 'react-dom'] },
	// Keep Rust errors on the screen.
	clearScreen: false,
	server: {
		// `devUrl` in src-tauri/tauri.conf.json names this port, so it must not move.
		port: 5173,
		strictPort: true,
		watch: { ignored: ['**/src-tauri/**'] },
		fs: { allow: ['.', '../vendor'] },
	},
	test: { environment: 'jsdom', setupFiles: ['src/test-setup.ts'] },
	envPrefix: ['VITE_', 'TAURI_ENV_'],
	build: {
		// The oldest web views Tauri runs on.
		target:
			process.env['TAURI_ENV_PLATFORM'] === 'windows'
				? 'chrome105'
				: 'safari13',
		minify: process.env['TAURI_ENV_DEBUG'] === undefined,
		sourcemap: process.env['TAURI_ENV_DEBUG'] !== undefined,
	},
});
