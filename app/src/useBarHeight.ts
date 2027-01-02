import { useLayoutEffect, useRef } from 'react';

/** Keep sticky rows and scroll targets clear of controls that wrap or resize. */
export function useBarHeight<T extends HTMLElement>(property: string) {
	const ref = useRef<T>(null);
	useLayoutEffect(() => {
		const bar = ref.current;
		const page = bar?.closest<HTMLElement>('.ds-page');
		if (!bar || !page || typeof ResizeObserver === 'undefined') return;
		const measure = () =>
			page.style.setProperty(property, `${bar.offsetHeight}px`);
		measure();
		const observer = new ResizeObserver(measure);
		observer.observe(bar, { box: 'border-box' });
		return () => {
			observer.disconnect();
			page.style.removeProperty(property);
		};
	}, [property]);
	return ref;
}
