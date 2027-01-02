import { useCallback, useRef } from 'react';

/** Runs a request, unless another one runs. It says whether it did. */
export type Alone = (ask: () => Promise<void>) => Promise<boolean>;

/** Each request costs the writer money, so only one runs at a time, whatever it is for. */
export function useAlone(): Alone {
	const isBusy = useRef(false);
	return useCallback(async (ask) => {
		if (isBusy.current) {
			return false;
		}
		isBusy.current = true;
		try {
			await ask();
		} finally {
			isBusy.current = false;
		}
		return true;
	}, []);
}

export const BUSY =
	'The model is still busy with the last thing that you asked. Try again in a moment.';
