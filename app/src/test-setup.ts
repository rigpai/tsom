import { cleanup } from '@testing-library/react';
import { afterEach, vi } from 'vitest';

// jsdom lays out nothing, so it has no scrolling.
Element.prototype.scrollIntoView = vi.fn();
window.scrollTo = vi.fn();

afterEach(cleanup);
