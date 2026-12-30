import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// These settings follow Tauri's guide for Vite: https://tauri.app/start/frontend/vite/
export default defineConfig({
	plugins: [react()],
	// Keep Rust errors on the screen.
	clearScreen: false,
	server: {
		// `devUrl` in src-tauri/tauri.conf.json names this port, so it must not move.
		port: 5173,
		strictPort: true,
		watch: { ignored: ['**/src-tauri/**'] },
	},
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
