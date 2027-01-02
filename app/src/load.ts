import { useCallback, useRef, useState } from 'react';

/** An answer that the page waits for. */
export type Load<T> =
	| { state: 'none' }
	| { state: 'loading' }
	/** `isOld` while the answer to a quiet question is on its way. */
	| { state: 'ready'; value: T; isOld?: boolean }
	| { state: 'failed'; reason: string };

/** An error's own words. A command of the app refuses with a string. */
export function reasonOf(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

/**
 * Holds the answer to the last question. An answer to an earlier one is dropped. A quiet question leaves the answer before
 * it in place until its own comes.
 */
export function useLoad<T>(): [
	Load<T>,
	(ask: () => Promise<T>, isQuiet?: boolean) => Promise<void>,
	() => void,
] {
	const [load, setLoad] = useState<Load<T>>({ state: 'none' });
	const last = useRef(0);
	const start = useCallback(async (ask: () => Promise<T>, isQuiet = false) => {
		last.current += 1;
		const turn = last.current;
		setLoad((now) =>
			isQuiet && now.state === 'ready'
				? { ...now, isOld: true }
				: { state: 'loading' },
		);
		let next: Load<T>;
		try {
			next = { state: 'ready', value: await ask() };
		} catch (error) {
			next = { state: 'failed', reason: reasonOf(error) };
		}
		if (turn === last.current) {
			setLoad(next);
		}
	}, []);
	const clear = useCallback(() => {
		// A late reply must not put back a result the writer cleared.
		last.current += 1;
		setLoad({ state: 'none' });
	}, []);
	return [load, start, clear];
}
