import { cleanup } from '@testing-library/react';
import { afterEach, vi } from 'vitest';

// jsdom lays out nothing, so it has no scrolling.
Element.prototype.scrollIntoView = vi.fn();
window.scrollTo = vi.fn();
const nowhere = () => new DOMRect();
Range.prototype.getBoundingClientRect = nowhere;
Range.prototype.getClientRects = () => [] as unknown as DOMRectList;

afterEach(cleanup);

// jsdom lays nothing out, so nothing is at any point.
document.elementFromPoint = () => null;
