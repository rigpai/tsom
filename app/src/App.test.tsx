import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { App } from './App.tsx';
import type { CheckReport, Engine } from './engine.ts';
import { recorded, recordedEngine } from './recorded.ts';

const button = (name: string | RegExp) => screen.getByRole('button', { name });
const panel = () =>
	within(screen.getByRole('complementary', { name: 'Evidence' }));
/** The first piece of the claim whose words begin so. */
function claim(name: RegExp): HTMLElement {
	const pieces = [...document.querySelectorAll<HTMLElement>('.app-claim')];
	const words = (one: HTMLElement) =>
		pieces
			.filter(
				(piece) =>
					piece === one ||
					(one.dataset['claim'] !== undefined &&
						piece.dataset['claim'] === one.dataset['claim']),
			)
			.map((piece) => piece.textContent)
			.join('');
	const found = pieces.find(
		(piece) => piece.id !== '' && name.test(words(piece)),
	);
	if (found === undefined) {
		throw new Error(`no claim ${name}`);
	}
	return found;
}

/** Opens the recorded project at one of its documents, with any part of the engine changed. */
async function open(title: string | RegExp, changes: Partial<Engine> = {}) {
	const asked: string[] = [];
	const engine: Engine = { ...recordedEngine, ...changes };
	const watched: Engine = {
		...engine,
		check: (root) => {
			asked.push('check');
			return engine.check(root);
		},
		evidence: (root, node, span) => {
			asked.push(node);
			return engine.evidence(root, node, span);
		},
	};
	render(<App engine={watched} />);
	fireEvent.click(button('Open a folder'));
	fireEvent.click(await screen.findByRole('button', { name: title }));
	await screen.findByRole('article');
	return asked;
}

const flat = (text: string | null) => (text ?? '').replace(/\s+/g, '');

const MEMO = /The river is lower in summer/;
const PLANK = /Keep the outlet gage/;

it('keeps the guide separate from the open manuscript', async () => {
	render(<App engine={recordedEngine} />);
	const outline = screen.getByRole('navigation', { name: 'Outline' });
	for (const link of within(outline).getAllByRole('link')) {
		const id = link.getAttribute('href')?.slice(1);
		expect(document.getElementById(id ?? '')?.textContent).toBe(
			link.textContent,
		);
	}
	expect(screen.getByText('Markdown footnote')).toBeTruthy();
	fireEvent.click(button('Open a folder'));
	await screen.findByRole('navigation', { name: 'Documents' });
	expect(screen.queryByText('Markdown footnote')).toBeNull();
});

it('closes the document list with Escape without changing the manuscript', async () => {
	await open(MEMO);
	const toggle = button(/^Documents/);
	expect(toggle.getAttribute('aria-expanded')).toBe('false');
	fireEvent.click(toggle);
	expect(toggle.getAttribute('aria-expanded')).toBe('true');
	const other = button(PLANK);
	other.focus();
	fireEvent.keyDown(other, { key: 'Escape' });
	expect(toggle.getAttribute('aria-expanded')).toBe('false');
	expect(document.activeElement).toBe(toggle);
	expect(button(MEMO).getAttribute('aria-current')).toBe('true');
});

describe('opening a folder', () => {
	it('checks once, lists each work and opens the first document', async () => {
		const asked: string[] = [];
		const check = async () => {
			asked.push('check');
			return recorded.check;
		};
		render(<App engine={{ ...recordedEngine, check }} />);
		fireEvent.click(button('Open a folder'));
		await screen.findByText('6 of 13 claims fail. Checked by yidam 0.39.0.');
		expect(asked).toEqual(['check']);
		expect(
			screen
				.getAllByRole('heading', { level: 2 })
				.map((heading) => heading.textContent),
		).toEqual(['Evidence', 'ledger', 'memo']);
		expect(button('Examined and not used').getAttribute('aria-current')).toBe(
			'true',
		);
		expect(button(PLANK).getAttribute('aria-current')).toBeNull();
		expect(button(MEMO).textContent).toContain('5 failing');
		expect(button('Examined and not used').textContent).not.toContain(
			'failing',
		);
	});

	it('stays where it is when the writer chooses no folder', async () => {
		render(
			<App engine={{ ...recordedEngine, chooseFolder: async () => null }} />,
		);
		await act(async () => fireEvent.click(button('Open a folder')));
		expect(button('Open a folder')).toBeTruthy();
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('gives the reason when the folder holds no corpus', async () => {
		render(
			<App
				engine={{
					...recordedEngine,
					// A command of the app refuses with a string.
					openProject: () => Promise.reject('/x holds no corpus'),
				}}
			/>,
		);
		fireEvent.click(button('Open a folder'));
		expect((await screen.findByRole('alert')).textContent).toBe(
			'/x holds no corpus',
		);
	});

	it('says that the works name no file', async () => {
		render(
			<App
				engine={{
					...recordedEngine,
					openProject: async () => ({
						...recorded.project,
						works: [{ name: 'memo', files: [] }],
					}),
				}}
			/>,
		);
		fireEvent.click(button('Open a folder'));
		expect((await screen.findByRole('alert')).textContent).toContain(
			'name no file',
		);
	});
});

describe('the page', () => {
	it('shows every word of each document', async () => {
		for (const [title, file] of [
			[MEMO, 'memo/summer-flow.md'],
			[PLANK, 'memo/keep-the-gage.md'],
			[/Examined/, 'ledger/examined.yml'],
		] as const) {
			await open(title);
			const page = flat(screen.getByRole('article').textContent);
			const document = recorded.documents[file];
			expect(document?.blocks.length).toBeGreaterThan(0);
			const words = JSON.stringify(document?.blocks, (key, value) =>
				['text', 'span', 'refusal', 'answer'].includes(key)
					? { said: value }
					: value,
			).matchAll(/"said":("(?:[^"\\]|\\.)*")/g);
			const times = new Map<string, number>();
			for (const [, said] of words) {
				const text = flat(JSON.parse(said ?? '""'));
				times.set(text, (times.get(text) ?? 0) + 1);
			}
			times.delete('');
			for (const [text, count] of times) {
				expect(page.split(text).length - 1, text).toBeGreaterThanOrEqual(count);
			}
			cleanup();
		}
	});

	it('marks each claim that failed, and no other', async () => {
		await open(MEMO);
		await waitFor(() =>
			expect(screen.getAllByText('The check failed this claim.')).toHaveLength(
				5,
			),
		);
		const failed = screen
			.getAllByTitle('The check failed this claim')
			.map((mark) => {
				const before = mark.previousElementSibling as HTMLElement | null;
				return before?.id || `claim-${before?.dataset['claim']}`;
			});
		expect(failed).toEqual(
			recorded.check.verdicts
				.filter(
					(verdict) => verdict.file === 'memo/summer-flow.md' && verdict.failed,
				)
				.map((verdict) => `claim-${verdict.claim}`),
		);
	});

	it('opens no address of the manuscript', async () => {
		await open(MEMO);
		const links = [...document.querySelectorAll('[href]')];
		expect(links.length).toBeGreaterThan(0);
		expect(
			links.every((link) => link.getAttribute('href')?.startsWith('#')),
		).toBe(true);
		expect(screen.getByTitle('https://example.com/wells').textContent).toBe(
			"town's page",
		);
	});

	it('shows a finding that stands at no claim above the page', async () => {
		await open(PLANK);
		expect(
			(await screen.findByText(/requires `What this does not know`/))
				.textContent,
		).toContain('newsletter');
	});

	it('lists the claims of a YAML file before the file as it is', async () => {
		await open('Examined and not used');
		fireEvent.click(claim(/^No count of the east shore wells was found\.$/));
		expect(panel().getByText(/rests on nothing/)).toBeTruthy();
		expect(screen.getByText(/^title: Examined and not used/)).toBeTruthy();
	});
});

describe('the evidence', () => {
	it('stands beside the sentence in hand', async () => {
		const asked = await open(MEMO);
		expect(panel().getByText(/Choose an underlined sentence/)).toBeTruthy();
		fireEvent.click(claim(/^August flow fell/));
		await panel().findByText('The lower river');
		await panel().findByText('The outlet gage');
		expect(asked).toEqual(['check', 'reach/lower-river', 'gage/outlet']);
		expect(panel().getByText('Claim 2 of 8, line 9')).toBeTruthy();
		const marked = panel().getAllByText(/./, { selector: 'mark' });
		expect(marked.map((mark) => mark.textContent)).toEqual([
			'In August its mean flow was **212 cubic feet per second in the 1980s** and 148 in the 2010s',
			"The gage at the lake's outlet has read the river since 1931.",
		]);
		expect(panel().getByText('survey-1968')).toBeTruthy();
		expect(panel().getByText(/^The sentence reports the fall/)).toBeTruthy();
	});

	it('tints every word that the claim in hand rests on', async () => {
		await open(MEMO);
		fireEvent.click(claim(/and the river may be dry/));
		expect(claim(/^August flow fell/).dataset['read']).toBe('true');
		expect(claim(/^August flow fell/).getAttribute('aria-current')).toBeNull();
		expect(claim(/and the river may/).getAttribute('aria-current')).toBe(
			'true',
		);
		expect(claim(/^The gage at the outlet/).dataset['read']).toBe('false');
	});

	it('shows what yidam said of it, and what each destination admits', async () => {
		await open(MEMO);
		await screen.findAllByText('The check failed this claim.');
		fireEvent.click(claim(/^The east shore wells/));
		expect(panel().getByText('Error from yidam')).toBeTruthy();
		expect(panel().getByText('derive-beyond-reach')).toBeTruthy();
		const facts = () =>
			panel()
				.getAllByRole('definition')
				.map((fact) => fact.textContent);
		expect(facts()).toEqual([
			'inference',
			'Strong enough',
			'Too weak',
			'inference',
			'inference',
		]);
		// The quote has drifted, so yidam weighed nothing, and the page must not guess.
		fireEvent.click(claim(/^The old mill wheel/));
		expect(facts()).toEqual([
			'yidam gave none',
			'Not said',
			'Not said',
			'yidam gave none',
			'verified',
		]);
		await panel().findByText('No paragraph of the node holds these words.');
		// Nothing defines the marker, so there is no anchor to show.
		fireEvent.click(claim(/^See the/));
		expect(panel().getByText('Error from tsom')).toBeTruthy();
		expect(panel().queryByText(/rests on nothing/)).toBeNull();
	});

	it('gives each anchor its own standing', async () => {
		const check: CheckReport = {
			...recorded.check,
			verdicts: recorded.check.verdicts.map((verdict) => ({
				...verdict,
				standings: verdict.standings.map((_, at) => `standing ${at}`),
			})),
		};
		await open(MEMO, { check: async () => check });
		await screen.findAllByText('The check failed this claim.');
		fireEvent.click(claim(/^August flow fell/));
		expect(
			panel()
				.getAllByText(/^standing/)
				.map((badge) => badge.textContent),
		).toEqual(['standing 0', 'standing 1']);
	});

	it('keeps mobile steps in Evidence and links back to the current sentence', async () => {
		await open(MEMO);
		const evidence = document.getElementById('evidence');
		const scroll = vi.mocked(Element.prototype.scrollIntoView);
		let stacked = true;
		vi.stubGlobal('matchMedia', (query: string) => ({
			matches: stacked && query === '(width < 48rem)',
		}));
		try {
			const back = () =>
				panel().queryByRole('link', { name: 'Back to sentence' });
			expect(back()).toBeNull();
			for (const [direction, index] of [
				['Next', 0],
				['Next', 1],
				['Previous', 0],
			] as const) {
				scroll.mockClear();
				fireEvent.click(button(direction));
				expect(scroll.mock.contexts).toEqual([evidence]);
				const current = document.querySelector('.app-claim[aria-current]');
				expect(current?.id).toBe(`claim-${index}`);
				expect(back()?.getAttribute('href')).toBe(`#${current?.id}`);
			}
			// Widen the same window. The manuscript should follow the next step again.
			stacked = false;
			scroll.mockClear();
			fireEvent.click(button('Next'));
			expect(scroll.mock.contexts).toEqual([claim(/^August flow fell/)]);
		} finally {
			vi.unstubAllGlobals();
			scroll.mockClear();
		}
	});

	it('walks from claim to claim, and stops at each end', async () => {
		await open(PLANK);
		const disabled = (name: string) =>
			(button(name) as HTMLButtonElement).disabled;
		expect([disabled('Previous'), disabled('Next')]).toEqual([true, false]);
		const seen = [];
		for (let at = 0; at < 3; at += 1) {
			fireEvent.click(button('Next'));
			seen.push(panel().getByText(/^Claim/).textContent);
		}
		expect(seen).toEqual([
			'Claim 1 of 3, line 6',
			'Claim 2 of 3, line 11',
			'Claim 3 of 3, line 15',
		]);
		expect([disabled('Previous'), disabled('Next')]).toEqual([false, true]);
		fireEvent.click(button('Previous'));
		expect(panel().getByText('Claim 2 of 3, line 11')).toBeTruthy();
	});

	it('gives the reason when a node does not read', async () => {
		await open(PLANK, {
			evidence: () => Promise.reject('unknown-node'),
		});
		fireEvent.click(button('Next'));
		expect((await panel().findByRole('alert')).textContent).toBe(
			'The node could not be read. unknown-node',
		);
	});
});

describe('the check', () => {
	it('gives no verdict when it could not run, and the page still reads', async () => {
		await open(MEMO, {
			check: () => Promise.reject('no yidam was found'),
		});
		expect((await screen.findByRole('alert')).textContent).toBe(
			'The check could not run. no yidam was found',
		);
		expect(screen.getByText('No verdict')).toBeTruthy();
		expect(screen.queryByText('The check failed this claim.')).toBeNull();
		fireEvent.click(claim(/^The east shore wells/));
		await panel().findByText('The outlet gage');
		expect(panel().queryByText('Tier')).toBeNull();
	});

	it('runs again when asked, and reads the file and the nodes again', async () => {
		let reads = 0;
		const asked = await open(PLANK, {
			readDocument: (root, file) => {
				reads += 1;
				return recordedEngine.readDocument(root, file);
			},
		});
		fireEvent.click(button('Next'));
		await panel().findByText('The outlet gage');
		const before = reads;
		await act(async () => fireEvent.click(button('Check again')));
		expect(reads).toBe(before + 1);
		expect(asked).toEqual(['check', 'gage/outlet', 'check', 'gage/outlet']);
		expect(panel().getByText('Claim 1 of 3, line 6')).toBeTruthy();
	});

	it('shows no verdict on a text that it did not read', async () => {
		const moved: CheckReport = {
			...recorded.check,
			verdicts: recorded.check.verdicts.map((verdict) => ({
				...verdict,
				line: verdict.line + 1,
			})),
		};
		await open(MEMO, { check: async () => moved });
		expect((await screen.findByRole('alert')).textContent).toContain(
			'not the one that was checked',
		);
		expect(screen.queryByText('The check failed this claim.')).toBeNull();
		fireEvent.click(claim(/^The east shore wells/));
		expect(panel().queryByText('Tier')).toBeNull();
	});

	it('drops the answer to a question that it no longer asks', async () => {
		const waiting: Record<string, () => void> = {};
		render(
			<App
				engine={{
					...recordedEngine,
					readDocument: async (root, file) => {
						await new Promise<void>((resolve) => {
							waiting[file] = resolve;
						});
						return recordedEngine.readDocument(root, file);
					},
				}}
			/>,
		);
		fireEvent.click(button('Open a folder'));
		fireEvent.click(await screen.findByRole('button', { name: PLANK }));
		fireEvent.click(button(MEMO));
		await act(async () => waiting['memo/summer-flow.md']?.());
		await act(async () => waiting['memo/keep-the-gage.md']?.());
		expect(screen.getByRole('heading', { level: 1 }).textContent).toBe(
			'The river is lower in summer',
		);
	});
});
