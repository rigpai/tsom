import {
	act,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { App } from './App.tsx';
import type {
	Change,
	CheckReport,
	Claim,
	Engine,
	Finding,
	ManuscriptDocument,
	Verdict,
} from './engine.ts';
import { recorded, recordedEngine } from './recorded.ts';

const FILE = 'memo/summer-flow.md';
const MEMO = /The river is lower in summer/;
const button = (name: string | RegExp) => screen.getByRole('button', { name });
const page = () =>
	screen.getByRole('textbox', { name: 'Text of the manuscript' });
const saved = () => document.querySelector('.app-saved')?.textContent;
const memo = recorded.documents[FILE] as ManuscriptDocument;
const edit = (at: number) => recorded.saves[at] as (typeof recorded.saves)[0];

const nothing = () => {};
/** How many places on the page say that the second claim is there. */
const marked = () => document.querySelectorAll('[id="claim-1"]').length;

/** A promise, and what ends it. */
function gate(): [Promise<void>, () => void] {
	let finish = nothing;
	const wait = new Promise<void>((resolve) => {
		finish = resolve;
	});
	return [wait, () => finish()];
}

interface Asked {
	checks: number;
	saves: { version: string; changes: Change[] }[];
	held: boolean[];
}

/** Opens the memo in the recorded project, with any part of the engine changed. */
async function open(changes: Partial<Engine> = {}): Promise<Asked> {
	const asked: Asked = { checks: 0, saves: [], held: [] };
	const engine = { ...recordedEngine, ...changes };
	render(
		<App
			engine={{
				...engine,
				check: (root) => {
					asked.checks += 1;
					return engine.check(root);
				},
				save: (root, file, version, sent) => {
					asked.saves.push({ version, changes: sent });
					return engine.save(root, file, version, sent);
				},
				holdWindow: async (isHeld) => {
					asked.held.push(isHeld);
				},
			}}
		/>,
	);
	fireEvent.click(button('Open a folder'));
	fireEvent.click(await screen.findByRole('button', { name: MEMO }));
	await screen.findByRole('textbox');
	await screen.findAllByText('The check failed this claim.');
	return asked;
}

/** The text on the page that holds `words`, and where they start in it. */
function find(words: string): [Text, number] {
	const walker = document.createTreeWalker(page(), NodeFilter.SHOW_TEXT);
	while (walker.nextNode()) {
		const text = walker.currentNode as Text;
		const at = text.data.indexOf(words);
		if (at >= 0) {
			return [text, at];
		}
	}
	throw new Error(`the page does not say "${words}"`);
}

/** The words of a claim on the page. */
const wordsOf = (claim: number) =>
	[...document.querySelectorAll(`[data-claim="${claim}"]`)]
		.map((piece) => piece.textContent)
		.join('');

/** Selects as a mouse does. The editor hears of it from the browser. */
async function select(words: string, until = words) {
	const [from, start] = find(words);
	const [to, end] = find(until);
	await act(async () => {
		page().focus();
		getSelection()?.setBaseAndExtent(from, start, to, end + until.length);
		document.dispatchEvent(new Event('selectionchange'));
		await new Promise((resolve) => setTimeout(resolve, 30));
	});
}

/** Chooses a block that the writer cannot edit. */
async function choose(words: string) {
	const block = [...document.querySelectorAll('.app-kept')].find((one) =>
		one.textContent?.includes(words),
	);
	await act(async () => {
		page().focus();
		getSelection()?.collapse(block ?? null, 0);
		document.dispatchEvent(new Event('selectionchange'));
		await new Promise((resolve) => setTimeout(resolve, 30));
	});
}

/** A clipboard, because jsdom has none. */
function clipboard() {
	const held = new Map<string, string>();
	return {
		clearData: () => held.clear(),
		setData: (kind: string, text: string) => void held.set(kind, text),
		getData: (kind: string) => held.get(kind) ?? '',
	};
}

/** Puts `now` where `words` were, as a browser does when the writer types. */
async function type(words: string, now: string) {
	const [text, at] = find(words);
	// The caret is there first. Without it, the editor reads a deletion as Backspace.
	await act(async () => {
		page().focus();
		getSelection()?.collapse(text, at + words.length);
		document.dispatchEvent(new Event('selectionchange'));
		await new Promise((resolve) => setTimeout(resolve, 30));
	});
	await act(async () => {
		page().focus();
		text.replaceData(at, words.length, now);
		getSelection()?.collapse(text, at + now.length);
		await new Promise((resolve) => setTimeout(resolve, 30));
	});
}

const press = (key: string, more: KeyboardEventInit = {}) =>
	act(async () => {
		const [isCtrl, isShift] = [more.ctrlKey ?? false, more.shiftKey ?? false];
		fireEvent.keyDown(page(), { key, ctrlKey: isCtrl, shiftKey: isShift });
	});
const click = (name: string | RegExp) =>
	act(async () => {
		fireEvent.click(button(name));
	});
/** The first two edits of `app/example/edits.json`. */
async function editWords() {
	await type('nine miles', 'ten miles');
	await select('lower');
	await click('Bold');
	await type('almost a third', 'nearly a third');
}

const paste = (html: string) =>
	act(async () => {
		const clipboardData = clipboard();
		clipboardData.setData('text/html', html);
		fireEvent.paste(page(), { clipboardData });
	});

const kept = () => document.querySelectorAll('.app-kept').length;

const elsewhere = (html: string) =>
	html.replaceAll(/data-page="[^"]*"/g, 'data-page="another"');

const dialog = () => within(screen.getByRole('dialog'));

const title = () => screen.getByRole('heading', { level: 1 }).textContent;

const breaks = () => page().querySelectorAll('p br:not([class])').length;

const style = () =>
	screen.getByRole('combobox', { name: 'Style' }) as HTMLSelectElement;

const parents = () => {
	const [text] = find('The lake drains');
	return [
		text.parentElement?.tagName,
		text.parentElement?.parentElement?.tagName,
	];
};

const cut = async (how: 'cut' | 'copy', clipboardData = clipboard()) => {
	await act(async () => void fireEvent[how](page(), { clipboardData }));
	return clipboardData;
};

const answer = (name: string) =>
	act(async () => {
		fireEvent.click(dialog().getByRole('button', { name }));
	});

describe('a save', () => {
	it('sends the blocks that changed, and no other', async () => {
		const asked = await open();
		expect(saved()).toBe('Saved');
		expect((button('Save') as HTMLButtonElement).disabled).toBe(true);
		await editWords();
		expect(saved()).toBe('Not saved');
		expect(asked.saves).toEqual([]);
		await click('Save');
		expect(asked.saves).toEqual([
			{ version: memo.version, changes: edit(0).changes },
		]);
		expect(saved()).toBe('Saved');
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('is checked, and leaves the page as it was', async () => {
		const asked = await open();
		await editWords();
		const before = page();
		await press('s', { ctrlKey: true });
		expect(asked.saves).toHaveLength(1);
		expect(asked.checks).toBe(2);
		expect(page()).toBe(before);
		expect(document.querySelectorAll('.app-failed')).toHaveLength(5);
		// Nothing is left to save.
		await press('s', { ctrlKey: true });
		expect(asked.saves).toHaveLength(1);
		expect(asked.checks).toBe(2);
	});

	it('sends the blocks that are kept by their place in the file', async () => {
		const asked = await open();
		await type('What may have caused it', 'Causes');
		await select('The lake drains', 'say about it.');
		await act(async () => {
			fireEvent.change(screen.getByRole('combobox', { name: 'Style' }), {
				target: { value: 'quote' },
			});
		});
		await choose('| Decade |');
		await press('Backspace');
		await click('Save');
		expect(asked.saves[0]?.changes).toEqual(edit(1).changes);
		expect(saved()).toBe('Saved');
		// The page never knew how the table was written, so an undo cannot bring it back.
		expect((button('Undo') as HTMLButtonElement).disabled).toBe(true);
	});

	it('moves a block that is kept', async () => {
		const asked = await open();
		const clipboardData = clipboard();
		await choose('| Decade |');
		await act(async () => void fireEvent.cut(page(), { clipboardData }));
		expect(page().textContent).not.toContain('| Decade |');
		await type('about it.', 'about it. ');
		await act(async () => void fireEvent.paste(page(), { clipboardData }));
		expect(page().textContent).toContain('| Decade |');
		await click('Save');
		expect(asked.saves[0]?.changes).toEqual(edit(2).changes);
		expect(saved()).toBe('Saved');
		expect((button('Undo') as HTMLButtonElement).disabled).toBe(false);
	});

	it('can be undone, and saved again', async () => {
		const versions: string[] = [];
		const asked = await open({
			save: async (root, file, version, changes) => {
				versions.push(version);
				return versions.length === 1
					? recordedEngine.save(root, file, version, changes)
					: memo;
			},
		});
		await editWords();
		await click('Save');
		for (let times = 0; times < 5 && !/nine miles/.test(page().textContent); ) {
			times += 1;
			await click('Undo');
		}
		expect(saved()).toBe('Not saved');
		await click('Save');
		expect(versions).toEqual([memo.version, edit(0).document.version]);
		expect(JSON.stringify(asked.saves[1]?.changes)).toContain('nine miles');
		expect(saved()).toBe('Saved');
	});

	it('keeps what the writer types while it runs for the next one', async () => {
		let finish = nothing;
		const asked = await open({
			save: async (...question) => {
				await new Promise<void>((resolve) => {
					finish = resolve;
				});
				return recordedEngine.save(...question);
			},
		});
		await editWords();
		await click('Save');
		await type('The gage at', 'The old gage at');
		await act(async () => finish());
		await waitFor(() => expect(asked.checks).toBe(2));
		expect(page().textContent).toContain('The old gage at');
		expect(wordsOf(0)).toMatch(/^The old gage at .* reads\.gage$/);
		expect(saved()).toBe('Not saved');
		await click('Save');
		expect(asked.saves[1]?.version).toBe(edit(0).document.version);
		expect(asked.saves[1]?.changes).toHaveLength(1);
		await act(async () => finish());
	});

	it('shows that it is being checked, and no old verdict as a fault', async () => {
		const [wait, finish] = gate();
		let checks = 0;
		await open({
			check: async () => {
				checks += 1;
				if (checks > 1) {
					await wait;
				}
				return recorded.check;
			},
			// Each claim stands lower now, so the verdicts are not of this text.
			save: async () => ({
				...edit(0).document,
				claims: edit(0).document.claims.map((claim) => ({
					...claim,
					line: claim.line + 1,
				})),
			}),
		});
		await editWords();
		await click('Save');
		expect(screen.getByText('Checking.')).toBeTruthy();
		expect(screen.queryByRole('alert')).toBeNull();
		await act(async () => finish());
		expect(screen.queryByText('Checking.')).toBeNull();
		expect(screen.getByRole('alert').textContent).toContain(
			'not the one that was checked',
		);
	});

	it('that gives another page than this one shows that page', async () => {
		await open({ save: async () => edit(2).document });
		await type('nine miles', 'ten miles');
		await type('What may have caused it', '');
		await click('Save');
		expect(page().textContent).toContain('nine miles');
		expect(saved()).toBe('Saved');
	});

	it('can be tried again after a refusal', async () => {
		let times = 0;
		await open({
			save: (...question) => {
				times += 1;
				return times === 1
					? Promise.reject('no')
					: recordedEngine.save(...question);
			},
		});
		await editWords();
		await click('Save');
		expect(screen.getByRole('alert')).toBeTruthy();
		await click('Save');
		expect(saved()).toBe('Saved');
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('takes its key from the browser', async () => {
		await open();
		// A browser would save the page itself.
		expect(fireEvent.keyDown(page(), { key: 's', metaKey: true })).toBe(false);
		expect(fireEvent.keyDown(page(), { key: 's' })).toBe(true);
	});

	it('that the engine refuses says why, and loses nothing', async () => {
		const asked = await open({
			// A command of the app refuses with a string.
			save: () => Promise.reject('`a.md` changed on disk after it was opened'),
		});
		await type('nine miles', 'ten miles');
		await click('Save');
		const alert = screen.getByRole('alert');
		expect(alert.textContent).toContain('Your changes are not saved.');
		expect(alert.textContent).toContain('changed on disk');
		expect(page().textContent).toContain('ten miles');
		expect(saved()).toBe('Not saved');
		expect(asked.checks).toBe(1);
		await click('Dismiss notification');
		expect(screen.queryByRole('alert')).toBeNull();
	});
});

describe('the writer', () => {
	it('sees the evidence of the sentence that they are in', async () => {
		await open();
		await select('August flow');
		expect(screen.getByText('Claim 2 of 8, line 9')).toBeTruthy();
		await type('August flow', 'The August flow');
		await select('almost');
		expect(screen.getByText('Claim 2 of 8, line 9')).toBeTruthy();
	});

	it('sees the evidence of the anchor that they choose, also after a save', async () => {
		const plank = recorded.documents['memo/keep-the-gage.md'];
		await open({
			save: async () => ({ ...(plank as ManuscriptDocument), version: 'next' }),
		});
		await click(/Keep the outlet gage/);
		await waitFor(() => find('No other record'));
		await choose('The steady fall in summer flow');
		expect(screen.getByText(/^Claim 2 of 3/)).toBeTruthy();
		await type('No other record', 'No record');
		await click('Save');
		expect(saved()).toBe('Saved');
		expect(screen.getByText(/^Claim 2 of 3/)).toBeTruthy();
	});

	it('cannot type into an anchor, or over it', async () => {
		await open();
		await choose('| Decade |');
		const before = page().textContent;
		const letter = { key: 'x', charCode: 120 };
		await act(async () => void fireEvent.keyPress(page(), letter));
		expect(page().textContent).toBe(before);
		expect(saved()).toBe('Saved');
		expect((style() as HTMLSelectElement).disabled).toBe(true);
		expect((button('Bold') as HTMLButtonElement).disabled).toBe(true);
	});

	it('breaks a line in a paragraph, and not in a heading', async () => {
		await open();
		await select('record shows');
		await press('Enter', { shiftKey: true });
		expect(saved()).toBe('Saved');
		await select('nine miles');
		await press('Enter', { shiftKey: true });
		expect(breaks()).toBe(1);
		expect(saved()).toBe('Not saved');
	});

	it('finds each claim and heading once, also in words of two kinds', async () => {
		await open();
		await select('almost');
		await click('Bold');
		expect(
			document.querySelectorAll('[data-claim="1"]').length,
		).toBeGreaterThan(2);
		expect(document.querySelectorAll('[id="claim-1"]')).toHaveLength(1);
		expect(document.getElementById('claim-1')?.textContent).toMatch(/^August/);
		expect(document.getElementById('line-6')?.textContent).toBe(
			'What the record shows',
		);
	});

	it('keeps the claim in hand when a save moves it', async () => {
		const moved: ManuscriptDocument = JSON.parse(JSON.stringify(memo));
		// The engine counts the claims from the top, so one fewer there moves the rest.
		const text = JSON.stringify(moved.blocks).replaceAll(
			/"claim":(\d)/g,
			(_, claim) => `"claim":${(Number(claim) + 7) % 8}`,
		);
		moved.blocks = JSON.parse(text);
		moved.version = 'moved';
		await open({ save: async () => moved });
		await select('August flow');
		await type('August flow', 'The August flow');
		await click('Save');
		expect(screen.getByText(/^Claim 1 of 8/)).toBeTruthy();
	});

	it('formats words, and undoes it', async () => {
		await open();
		await select('drains');
		await press('b', { ctrlKey: true });
		expect(find('drains')[0].parentElement?.tagName).toBe('STRONG');
		expect(button('Bold').getAttribute('aria-pressed')).toBe('true');
		await press('z', { ctrlKey: true });
		expect(find('drains')[0].parentElement?.tagName).toBe('P');
		expect(saved()).toBe('Saved');
	});

	it('undoes from the menu of the system', async () => {
		await open();
		await type('nine miles', 'ten miles');
		await act(async () => {
			const event = new InputEvent('beforeinput', {
				inputType: 'historyUndo',
				bubbles: true,
				cancelable: true,
			});
			page().dispatchEvent(event);
			expect(event.defaultPrevented).toBe(true);
		});
		expect(page().textContent).toContain('nine miles');
	});

	it('makes a heading of a quotation, and a quotation of a heading', async () => {
		await open();
		const become = (value: string) =>
			act(async () => {
				fireEvent.change(style(), { target: { value } });
			});
		await select('The lake drains');
		expect(style().value).toBe('text');
		await become('quote');
		expect(parents()).toEqual(['P', 'BLOCKQUOTE']);
		expect(style().value).toBe('quote');
		await become('3');
		expect(parents()).toEqual(['H3', 'DIV']);
		await become('quote');
		expect(parents()).toEqual(['P', 'BLOCKQUOTE']);
		await become('text');
		expect(parents()).toEqual(['P', 'DIV']);
		expect(saved()).toBe('Saved');
	});
});

describe('the clipboard', () => {
	it('copies a block that is kept, and its claims stay at the first', async () => {
		const asked = await open({
			save: () => Promise.reject('only what is sent matters here'),
		});
		const before = kept();
		await choose('Footnote gage');
		const html = (await cut('copy')).getData('text/html');
		await select('say about it.');
		await paste(html);
		expect(kept()).toBe(before + 1);
		await click('Save');
		const sent = JSON.stringify(asked.saves[0]?.changes);
		expect(sent).toContain('{"kind":"kept","block":4}');
	});

	it('marks the claim of an anchor once, where it was moved or copied from', async () => {
		await open();
		await click(/Keep the outlet gage/);
		await waitFor(() => find('No other record'));
		const before = [kept(), marked()];
		expect(before[1]).toBe(1);
		await choose('The steady fall in summer flow');
		const html = (await cut('cut')).getData('text/html');
		expect(marked()).toBe(0);
		await select('of the river is as long.');
		await paste(html);
		expect([kept(), marked()]).toEqual(before);
		await select('The fall in');
		await paste(html);
		expect([kept(), marked()]).toEqual([(before[0] ?? 0) + 1, before[1]]);
	});

	it('pastes the anchor of another page as a quotation', async () => {
		await open();
		await click(/Keep the outlet gage/);
		await waitFor(() => find('No other record'));
		await choose('The steady fall in summer flow');
		const html = (await cut('copy')).getData('text/html');
		const before = [kept(), page().querySelectorAll('.app-claim').length];
		await select('of the river is as long.');
		await paste(elsewhere(html));
		expect([kept(), page().querySelectorAll('.app-claim').length]).toEqual(
			before,
		);
		const [text] = find('The steady fall');
		expect(text.parentElement?.closest('blockquote')).toBeTruthy();
	});

	it('pastes a block that has left the file as a quotation', async () => {
		await open({
			save: async () => {
				const blocks = memo.blocks.filter((_, at) => at !== 7);
				return { ...memo, version: 'next', blocks };
			},
		});
		await choose('| Decade |');
		const html = (await cut('cut')).getData('text/html');
		await click('Save');
		expect(saved()).toBe('Saved');
		const before = kept();
		await select('say about it.');
		await paste(html);
		expect(kept()).toBe(before);
		expect(page().textContent).toContain('| Decade |');
	});

	it('takes a marker along on its own page, and to no other', async () => {
		await open();
		const markers = () => page().querySelectorAll('sup').length;
		const before = markers();
		await select('The gage at the outlet', 'August flow');
		const html = (await cut('copy')).getData('text/html');
		expect(html).toContain('data-marker="gage"');
		await select('town can');
		await paste(html);
		expect(markers()).toBe(before + 1);
		await select('What may have');
		await paste(elsewhere(html));
		expect(markers()).toBe(before + 1);
		expect(page().textContent).not.toContain('reads.gage August flow caused');
		expect(page().textContent).toContain('reads. August flow caused');
	});

	it('takes only what the page can hold', async () => {
		await open();
		await select('town can');
		await paste(
			'<p onclick="x()">a <b>b</b><img src="https://example.com/x.png"><script>x</script></p><ul><li>c</li></ul>',
		);
		expect(page().querySelector('img[src], script, ul, [onclick]')).toBeNull();
		expect(find('b')[0]).toBeTruthy();
	});
});

it('opens another file that holds the same text', async () => {
	const twin = 'memo/keep-the-gage.md';
	await open({
		readDocument: async (_, file) => ({ ...memo, file }),
	});
	const before = page();
	await click(/Keep the outlet gage/);
	await waitFor(() => expect(page()).not.toBe(before));
	expect(button(/Keep the outlet gage/).title).toBe(twin);
});

describe('a file that tsom does not edit', () => {
	it('says so before the writer types', async () => {
		await open();
		await click('Examined and not used');
		await screen.findByText(
			'You can read this file here, and not edit it: tsom edits only Markdown.',
		);
		expect(screen.queryByRole('textbox')).toBeNull();
		expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
		expect(document.querySelector('[contenteditable="true"]')).toBeNull();
	});
});

describe('changes that are not saved', () => {
	it('hold the window until they are saved', async () => {
		const asked = await open();
		expect(asked.held).not.toContain(true);
		await editWords();
		expect(asked.held.at(-1)).toBe(true);
		await click('Save');
		expect(asked.held.at(-1)).toBe(false);
	});

	it.each([
		['Keep writing', MEMO, 0, 'Not saved'],
		['Do not save', /Keep the outlet gage/, 0, 'Saved'],
		['Save', /Keep the outlet gage/, 1, 'Saved'],
	])(
		'ask before another file opens: %s',
		async (choice, next, saves, state) => {
			const asked = await open();
			await editWords();
			await click(/Keep the outlet gage/);
			expect(title()).toMatch(MEMO);
			await answer(choice);
			await waitFor(() => expect(title()).toMatch(next));
			expect(screen.queryByRole('dialog')).toBeNull();
			expect(asked.saves).toHaveLength(saves);
			expect(saved()).toBe(state);
		},
	);

	it('stay when the save before leaving is refused', async () => {
		await open({ save: () => Promise.reject('no') });
		await type('nine miles', 'ten miles');
		await click(/Keep the outlet gage/);
		await answer('Save');
		expect(screen.queryByRole('dialog')).toBeNull();
		expect(screen.getByRole('alert').textContent).toContain('no');
		expect(title()).toMatch(MEMO);
		expect(page().textContent).toContain('ten miles');
	});

	it('ask before another folder opens', async () => {
		await open();
		await type('nine miles', 'ten miles');
		await click('Open another folder');
		expect(
			dialog().getByText(/has changes that are not in its file/),
		).toBeTruthy();
	});

	it('stay through another check', async () => {
		let reads = 0;
		const asked = await open({
			readDocument: (root, file) => {
				reads += 1;
				return recordedEngine.readDocument(root, file);
			},
		});
		await type('nine miles', 'ten miles');
		const before = reads;
		await click('Check again');
		await waitFor(() => expect(asked.checks).toBe(2));
		expect(reads).toBe(before);
		expect(page().textContent).toContain('ten miles');
	});
});

it('shows a file that another program changed', async () => {
	let text = memo;
	await open({ readDocument: async () => text });
	const before = page();
	await click('Check again');
	expect(page()).toBe(before);
	text = edit(0).document;
	await click('Check again');
	expect(page().textContent).toContain('ten miles');
});

const SENTENCE = 'The lake drains to the mill through nine miles of river.';
const REFUSAL = 'The figures do not establish that the flow will keep falling.';
const evidence = () => screen.getByRole('complementary');
const aimed = () =>
	[...document.querySelectorAll('.app-citing')]
		.map((piece) => piece.textContent)
		.join('') || null;
const write = (label: string, words: string) =>
	act(async () => {
		// The search field's form has the same name as the field.
		const field = screen.getByLabelText(label, { selector: 'input, textarea' });
		fireEvent.change(field, { target: { value: words } });
	});

/** Looks for the first sentence in the corpus, and opens the node that yidam puts first. */
async function look(changes: Partial<Engine> = {}) {
	const asked = await open(changes);
	await select('The lake', 'The lake');
	await caret('The lake');
	await click('Cite');
	await click(/^The lower river/);
	return asked;
}

const caret = (words: string) =>
	act(async () => {
		const [at, start] = find(words);
		page().focus();
		getSelection()?.collapse(at, start + 2);
		document.dispatchEvent(new Event('selectionchange'));
		await new Promise((resolve) => setTimeout(resolve, 30));
	});

/** The words that the writer has picked. */
const picked = () =>
	(screen.queryByLabelText('The words to cite') as HTMLTextAreaElement | null)
		?.value;

describe('a citation', () => {
	it('opens Cite at the top on phones and returns to the manuscript on Cancel', async () => {
		await open();
		await caret('The lake');
		const offset = getSelection()?.anchorOffset;
		vi.stubGlobal('matchMedia', (query: string) => ({
			matches: query === '(width < 48rem)',
		}));
		try {
			await click('Cite');
			const scroll = vi.mocked(Element.prototype.scrollIntoView);
			expect(scroll.mock.contexts.at(-1)).toBe(
				document.getElementById('evidence'),
			);
			expect(scroll).toHaveBeenLastCalledWith({ block: 'start' });
			// A writer can go back to the manuscript and ask again while Cite is open.
			await caret('The lake');
			await click('Cite');
			expect(document.activeElement).toBe(document.getElementById('evidence'));
			await click('Cancel');
			expect(document.activeElement).toBe(page());
			expect(getSelection()?.anchorOffset).toBe(offset);
		} finally {
			vi.unstubAllGlobals();
		}
	});

	it('returns to the result that opened the node and to the editor after Done', async () => {
		await open();
		await caret('The lake');
		await click('Cite');
		await write('Search the corpus', 'river');
		await click('Search');
		const results = within(
			screen.getByRole('list', { name: 'Nodes' }),
		).getAllByRole('button');
		expect(results[1]).toBe(button(/^The lower river/));
		await click(/^The lower river/);
		expect(document.activeElement).toBe(button('Back to the results'));
		await click('Back to the results');
		expect(document.activeElement).toBe(button(/^The lower river/));
		await click(/^The lower river/);
		await click(/^The lower river runs nine miles/);
		await click('Cite in a footnote');
		await click('Done');
		expect(document.activeElement).toBe(page());
		expect(saved()).toBe('Not saved');
	});

	it('renders a preview without turning the source into a link or changing its tags', async () => {
		await open();
		await caret('The lake');
		await click('Cite');
		const result = button(/^The lower river/);
		expect(result.querySelector('.app-snippet strong')?.textContent).toBe(
			'212 cubic feet per second in the 1980s',
		);
		expect(result.textContent).toContain('by the station record.');
		expect(result.textContent).toContain('[verified]');
		expect(result.querySelector('a')).toBeNull();
	});

	it('goes into a footnote, and the writer answers what the node refuses', async () => {
		const asked = await look();
		expect(aimed()).toBe(SENTENCE);
		await click(/^In August its mean flow/);
		expect(evidence().textContent).toContain('A footnote can answer this.');
		await click('Cite in a footnote');
		expect(aimed()).toBeNull();
		expect(saved()).toBe('Not saved');
		await write(
			'Your answer',
			'The sentence is about\nthe length of the river.',
		);
		await click('Answer');
		expect(asked.saves).toEqual([]);
		await click('Save');
		expect(asked.saves[0]?.changes).toEqual(edit(3).changes);
		expect(saved()).toBe('Saved');
		expect(document.querySelector('.app-toasts')).toBeNull();
		// The new claim is in hand, with its own evidence.
		expect(evidence().textContent).toContain('Claim 1 of 9');
		expect(evidence().textContent).toContain('about the length of the river.');
	});

	it('goes into the text as a quotation', async () => {
		const asked = await look();
		await click(/^The lower river runs nine miles/);
		await click('Quote in the text');
		expect(evidence().textContent).not.toContain('Your answer');
		await click('Save');
		expect(asked.saves[0]?.changes).toEqual(edit(4).changes);
		expect(saved()).toBe('Saved');
	});

	it('cannot be answered as a quotation in the text', async () => {
		await look();
		await click(/^In August its mean flow/);
		await click('Quote in the text');
		expect(evidence().textContent).toContain('The anchor is on the page.');
		expect(screen.queryByLabelText('Your answer')).toBeNull();
	});

	it('stops when the writer opens another document', async () => {
		await look();
		await click(/^Keep the outlet gage/);
		expect(screen.getByText('Evidence', { selector: 'h2' })).toBeTruthy();
	});

	it('takes the sentences between two, and lets go of them again', async () => {
		await look();
		expect(picked()).toBeUndefined();
		const last = /^The figures do/;
		await click(last);
		await click(/^In August its mean flow/);
		expect(picked()).toMatch(
			/^In August .*\[verified\] The figures do .* falling\.$/,
		);
		await click(last);
		expect(picked()).toBe(REFUSAL);
		await click(last);
		expect(picked()).toBeUndefined();
		// A quotation stays in one paragraph.
		await click(last);
		await click(/^The lower river runs nine miles/);
		expect(picked()).toMatch(/^The lower river runs .* dam\.$/);
	});

	it('can hold fewer words, and no others', async () => {
		const asked = await look({
			save: async () => {
				throw new Error('stop');
			},
		});
		await click(/^In August its mean flow/);
		const field = screen.getByLabelText('The words to cite');
		expect((field as HTMLTextAreaElement).readOnly).toBe(true);
		const words = (field as HTMLTextAreaElement).value;
		const from = words.indexOf('148');
		(field as HTMLTextAreaElement).setSelectionRange(from, from + 16);
		await click('Keep only what is selected');
		expect((field as HTMLTextAreaElement).value).toBe('148 in the 2010s,');
		await click('All the words');
		expect((field as HTMLTextAreaElement).value).toBe(words);
		(field as HTMLTextAreaElement).setSelectionRange(from - 4, from + 16);
		await click('Keep only what is selected');
		await click('Cite in a footnote');
		await click('Save');
		expect(JSON.stringify(asked.saves[0]?.changes)).toContain(
			'"span":"and\\n148 in the 2010s,"',
		);
	});

	it('says what yidam found once it is in the file, and not before', async () => {
		const finding = {
			file: memo.file,
			line: 4,
			finder: 'yidam',
			severity: 'error',
			node: 'reach/lower-river',
			check: 'derive-unanswered-refusal',
			message: 'The claim does not answer a refusal.',
		} as Finding;
		const report = await recordedEngine.check('');
		// Another claim with a footnote stands before the new one.
		const [added, ...others] = edit(3).document.claims as [Claim, Claim];
		const saves = {
			...edit(3).document,
			claims: [others[0], added, ...others.slice(1)],
		};
		const verdicts = (findings: Finding[]) => ({
			...report,
			verdicts: saves.claims.map((claim, at) => ({
				...(report.verdicts[0] as Verdict),
				file: saves.file,
				claim: at,
				line: claim.line,
				standings: claim.anchors.map(() => null),
				findings:
					claim === added ? findings : [{ ...finding, message: 'Another.' }],
			})),
		});
		let give: (report: CheckReport) => void = nothing;
		let checks = 0;
		await look({
			check: async () => {
				checks += 1;
				return checks === 1
					? report
					: new Promise((resolve) => {
							give = resolve;
						});
			},
			readDocument: async () => (checks > 1 ? saves : memo),
			save: async () => saves,
		});
		await click(/^In August its mean flow/);
		await click('Cite in a footnote');
		expect(evidence().textContent).toContain('Save, and yidam checks it.');
		await write('Your answer', 'Half an ans');
		await click('Save');
		expect(evidence().textContent).toContain('yidam is checking it.');
		await act(async () => give(verdicts([finding])));
		expect(evidence().textContent).toContain('yidam asks for an answer');
		expect(evidence().textContent).not.toContain('yidam found');
		expect(evidence().textContent).not.toContain(finding.message);
		expect(evidence().textContent).not.toContain('Another.');
		expect(evidence().textContent).not.toContain('is checking');
		expect(
			(screen.getByLabelText('Your answer') as HTMLTextAreaElement).value,
		).toBe('Half an ans');
		await click('Check again');
		const drift = { ...finding, check: 'derive-span-drift', message: 'Gone.' };
		await act(async () => give(verdicts([drift])));
		expect(evidence().textContent).toContain('yidam found this:');
		expect(evidence().textContent).toContain('Gone.');
		expect(evidence().textContent).not.toContain('yidam asks');
		await click('Check again');
		await act(async () => give(verdicts([])));
		expect(evidence().textContent).toContain('yidam found nothing wrong.');
	});

	it('is one step to undo', async () => {
		await look();
		const before = page().textContent;
		await click(/^The lower river runs nine miles/);
		await click('Cite in a footnote');
		expect(page().textContent).toContain('Footnote lower-river');
		await click('Undo');
		expect(page().textContent).toBe(before);
		expect(saved()).toBe('Saved');
		await click('Redo');
		expect(page().textContent).toContain('Footnote lower-river');
		// A second one for the same node has a label of its own.
		await click('Done');
		await caret('This memo asks');
		await click('Cite');
		expect(aimed()).toMatch(/^This memo asks .* about it\.$/);
	});

	it('adds nothing when the writer stops, or when the sentence goes', async () => {
		await look();
		await click('Cancel');
		expect(aimed()).toBeNull();
		expect(screen.getByText('Evidence', { selector: 'h2' })).toBeTruthy();
		expect(saved()).toBe('Saved');
		await caret('The lake');
		await click('Cite');
		await click(/^The lower river/);
		await click(/^The lower river runs nine miles/);
		await select(SENTENCE.slice(0, 20), 'of river.');
		await press('Backspace');
		const after = page().textContent;
		await click('Cite in a footnote');
		expect(screen.getByRole('alert').textContent).toContain('is gone');
		expect(page().textContent).toBe(after);
	});

	it('follows the sentence while the writer types around it', async () => {
		await look();
		await type('The river is', 'The long river is');
		expect(aimed()).toBe(SENTENCE);
		await click(/^The lower river runs nine miles/);
		await click('Cite in a footnote');
		expect(page().textContent).toContain(`${SENTENCE}lower-river This memo`);
	});

	it('marks the literal query in the preview and keeps the source intact', async () => {
		await open({
			search: async () => ({
				hits: [
					{
						label: 'The lower river',
						node: 'reach/lower-river',
						snippet: '**River** [river](river) and riverbed. [verified]',
					},
				],
				absence: null,
				by_words: true,
			}),
		});
		await caret('The lake');
		await click('Cite');
		expect(evidence().querySelector('mark')).toBeNull();
		await write('Search the corpus', '  RIVER  ');
		await click('Search');
		const hit = button(/^The lower river/);
		expect(
			Array.from(hit.querySelectorAll('mark'), (mark) => mark.textContent),
		).toEqual(['river', 'river', 'River', 'river', 'river']);
		expect(hit.querySelector('.app-snippet strong')?.textContent).toBe('River');
		expect(hit.querySelector('.app-snippet')?.textContent).toBe(
			'River river and riverbed. [verified]',
		);
		await click(/^The lower river/);
		await click(/^The lower river runs nine miles/);
		expect(picked()).toBe(
			"The lower river runs nine miles from the lake's outlet to the mill dam.",
		);
	});

	it('clears a pending search without submitting or bringing back stale hits', async () => {
		const [pending, finish] = gate();
		const search = vi.fn(async (root: string, query: string) => {
			await pending;
			return recordedEngine.search(root, query);
		});
		await open({ search });
		await caret('The lake');
		await click('Cite');
		await click('Clear search');
		const field = screen.getByRole('searchbox') as HTMLInputElement;
		expect(field.value).toBe('');
		expect(document.activeElement).toBe(field);
		expect(aimed()).toBe(SENTENCE);
		await act(async () => finish());
		expect(search).toHaveBeenCalledTimes(1);
		expect(evidence().textContent).toContain('Search to see matching nodes.');
		expect(screen.queryByRole('button', { name: 'Clear search' })).toBeNull();
	});

	it('drops the earlier passage as soon as the search changes', async () => {
		await look();
		await click(/^The lower river runs nine miles/);
		expect(picked()).toBeTruthy();
		await write('Search the corpus', 'zebra');
		expect(picked()).toBeUndefined();
		expect(
			screen.queryByRole('button', { name: 'Cite in a footnote' }),
		).toBeNull();
		expect(
			screen.queryByRole('button', { name: 'Back to the results' }),
		).toBeNull();
		expect(aimed()).toBe(SENTENCE);
		expect(saved()).toBe('Saved');
	});

	it('ignores an earlier response after editing during a search', async () => {
		const [pending, finish] = gate();
		await open({
			search: async (root, query) => {
				await pending;
				return recordedEngine.search(root, query);
			},
		});
		await caret('The lake');
		await click('Cite');
		expect((button('Search') as HTMLButtonElement).disabled).toBe(true);
		await write('Search the corpus', 'zebra');
		expect((button('Search') as HTMLButtonElement).disabled).toBe(false);
		await act(async () => finish());
		expect(evidence().textContent).not.toContain('yidam found');
		await click('Search');
		expect(evidence().textContent).toContain('yidam found nothing');
	});

	it('can retry a failed search with the submitted words', async () => {
		const queries: string[] = [];
		await open({
			search: async (root, query) => {
				queries.push(query);
				if (queries.length === 1) throw new Error('Unavailable');
				return recordedEngine.search(root, query);
			},
		});
		await caret('The lake');
		await click('Cite');
		expect(screen.getByRole('alert').textContent).toContain('Unavailable');
		button('Try again').focus();
		await click('Try again');
		expect(document.activeElement).toBe(screen.getByRole('searchbox'));
		expect(queries).toEqual([SENTENCE, SENTENCE]);
		expect(evidence().textContent).toContain('yidam found 3 nodes');
	});

	it('starts a new search when the writer asks, and says why one found nothing', async () => {
		const searches: string[] = [];
		await open({
			search: (root, query) => {
				searches.push(query);
				return recordedEngine.search(root, query);
			},
		});
		await caret('The lake');
		await click('Cite');
		expect(evidence().textContent).toContain('compared words and not meanings');
		await write('Search the corpus', 'zebra');
		expect(searches).toEqual([SENTENCE]);
		await click('Search');
		expect(searches).toEqual([SENTENCE, 'zebra']);
		expect(evidence().textContent).toContain('yidam found nothing');
		expect(evidence().querySelector('details')?.textContent).toContain(
			'none of the 3 node(s)',
		);
		await write('Search the corpus', 'other');
		await click('Search');
		expect(screen.getByRole('alert').textContent).toContain(
			'The search could not run. The recording does not hold this search.',
		);
		await write('Search the corpus', ' ');
		expect((button('Search') as HTMLButtonElement).disabled).toBe(true);
	});

	it('says why a node cannot be read', async () => {
		await look({
			readNode: async () => {
				throw new Error('no node');
			},
		});
		expect(screen.getByRole('alert').textContent).toContain('no node');
		await click('Back to the results');
		expect(button(/^The lower river/)).toBeTruthy();
	});

	it('can move before it is saved', async () => {
		const asked = await look();
		await click(/^The lower river runs nine miles/);
		await click('Cite in a footnote');
		const clipboardData = clipboard();
		await choose('Footnote lower-river');
		await act(async () => void fireEvent.cut(page(), { clipboardData }));
		expect(page().textContent).not.toContain('Footnote lower-river');
		await type('about it.', 'about it. ');
		await act(async () => void fireEvent.paste(page(), { clipboardData }));
		await click('Save');
		expect(asked.saves[0]?.changes[0]?.blocks[1]).toMatchObject({
			kind: 'footnote',
			label: 'lower-river',
		});
	});

	it('needs a sentence', async () => {
		await open();
		await choose('| Decade |');
		expect((button('Cite') as HTMLButtonElement).disabled).toBe(true);
		await caret('The lake');
		expect((button('Cite') as HTMLButtonElement).disabled).toBe(false);
	});
});

/** The headings of the panel, as a screen reader lists them. */
const headings = () =>
	within(evidence())
		.getAllByRole('heading')
		.map(
			(heading) =>
				`${heading.ariaLevel ?? heading.tagName.slice(1)} ${heading.textContent}`,
		);

it('gives each part of the panel its heading', async () => {
	await look();
	await click(/^In August its mean flow/);
	expect(headings()).toEqual([
		'2 Cite',
		'3 The lower river',
		'4 The words to cite',
		'4 The node refuses',
	]);
	await click('Cite in a footnote');
	expect(headings()).toEqual(['2 Cited', '3 Refusal']);
	await click('Done');
	await caret('August flow fell');
	expect(headings()).toEqual([
		'2 Evidence',
		'3 Wording',
		'3 The lower river',
		'4 In the node',
		'4 Sources that the node names',
		'3 The outlet gage',
		'4 In the node',
		'4 Sources that the node names',
		'3 Refusal',
		'3 The writer’s answer',
	]);
});

/** Opens the claim that yidam wants an answer for. */
const late = async (changes: Partial<Engine> = {}) => {
	const asked = await open(changes);
	await caret('The summer of 2024');
	return asked;
};

describe('an answer', () => {
	const WORDS = 'The sentence says nothing of later years.';

	it('is asked for where yidam asks for it', async () => {
		const asked = await late();
		await write('Your answer', WORDS);
		await click('Answer');
		expect(evidence().textContent).toContain('The answer is on the page.');
		await click('Save');
		expect(asked.saves[0]?.changes).toEqual(edit(5).changes);
		expect(saved()).toBe('Saved');
		expect(screen.queryByLabelText('Your answer')).toBeNull();
		expect(evidence().textContent).toContain(WORDS);
		// The footnote has a note that only the file knew. It still has it, so an undo works.
		expect((button('Undo') as HTMLButtonElement).disabled).toBe(false);
		await click('Undo');
		expect(saved()).toBe('Not saved');
		await click('Save');
		const notes = memo.blocks[15]?.content;
		expect(asked.saves[1]?.changes).toEqual([
			{ from: 15, to: 16, blocks: [notes] },
		]);
	});

	it('needs words, and is not asked for elsewhere', async () => {
		await late();
		expect((button('Answer') as HTMLButtonElement).disabled).toBe(true);
		await write('Your answer', ' \n');
		expect((button('Answer') as HTMLButtonElement).disabled).toBe(true);
		await caret('The gage at the outlet moved');
		expect(screen.queryByLabelText('Your answer')).toBeNull();
	});

	it('is not asked for where yidam found something else', async () => {
		await open({
			evidence: async (root, node, span) => ({
				...(await recordedEngine.evidence(root, node, span)),
				refusals: [REFUSAL],
			}),
		});
		await caret('The old mill wheel');
		expect(evidence().textContent).toContain('derive-span-drift');
		expect(screen.queryByLabelText('Your answer')).toBeNull();
	});

	it('stays in its field while yidam checks a save', async () => {
		let checks = 0;
		const claims = memo.claims.map((claim) => ({
			...claim,
			line: claim.line + 1,
		}));
		await late({
			check: async (root) => {
				checks += 1;
				return checks === 1
					? recordedEngine.check(root)
					: new Promise(() => {});
			},
			save: async () => ({ ...memo, version: 'next', claims }),
		});
		await write('Your answer', 'Half an ans');
		await type('nine miles', 'ten miles');
		await click('Save');
		expect(saved()).toBe('Saved');
		expect(
			(screen.getByLabelText('Your answer') as HTMLTextAreaElement).value,
		).toBe('Half an ans');
	});

	it('cannot be given in a file that tsom does not write', async () => {
		render(
			<App
				engine={{
					...recordedEngine,
					readDocument: async () => ({ ...memo, locked: 'it is a link' }),
				}}
			/>,
		);
		await click('Open a folder');
		await screen.findAllByText('The check failed this claim.');
		await act(async () => {
			fireEvent.click(document.getElementById('claim-1') as HTMLElement);
		});
		expect(evidence().textContent).toContain('The writer’s answer');
		expect(
			screen.queryByRole('button', { name: 'Change the answer' }),
		).toBeNull();
		expect(screen.queryByRole('button', { name: 'Cite' })).toBeNull();
	});

	it('can be changed', async () => {
		const asked = await open({
			save: async () => {
				throw new Error('stop');
			},
		});
		await caret('August flow fell');
		await click('Change the answer');
		const field = screen.getByLabelText('Your answer') as HTMLTextAreaElement;
		expect(field.value).toContain('The sentence reports the fall');
		expect((button('Change the answer') as HTMLButtonElement).disabled).toBe(
			true,
		);
		await write('Your answer', 'New words.');
		await click('Change the answer');
		await click('Save');
		const old = memo.blocks.find(
			({ content }) => content.kind === 'footnote' && content.label === 'flow',
		)?.content;
		const sent = asked.saves[0]?.changes[0]?.blocks[0];
		const want = JSON.stringify(old).replace(
			'The sentence reports the fall, and says nothing of later years.',
			'New words.',
		);
		expect(want).toContain('New words.');
		expect(sent).toEqual(JSON.parse(want));
	});

	it('leaves its claim in the panel when the cursor is in another one', async () => {
		await open();
		await caret('The gage at the outlet moved');
		await click('Next');
		const claim = /Claim 2 of/;
		expect(evidence().textContent).toMatch(claim);
		await click('Change the answer');
		fireEvent.change(screen.getByLabelText('Your answer'), {
			target: { value: 'It reports only the fall.' },
		});
		await click(/answer$/);
		expect(saved()).not.toBe('Saved');
		expect(evidence().textContent).toMatch(claim);
	});

	it('stays in its field over a save that did not hold it', async () => {
		await look();
		await click(/^In August its mean flow/);
		await click('Cite in a footnote');
		await write('Your answer', 'Half an ans');
		const held = { ...edit(3) };
		recorded.saves.push({
			...held,
			changes: withoutAnswer(held.changes),
		});
		await click('Save');
		recorded.saves.pop();
		expect(saved()).toBe('Saved');
		expect(evidence().textContent).toContain('The anchor is in the file.');
		expect(
			(screen.getByLabelText('Your answer') as HTMLTextAreaElement).value,
		).toBe('Half an ans');
		await click('Answer');
		expect(saved()).toBe('Not saved');
		await click('Done');
		expect(screen.getByText('Evidence', { selector: 'h2' })).toBeTruthy();
	});

	it('has no place below a quotation in the text', async () => {
		const quoted = edit(4).document;
		const at = quoted.claims.findIndex(({ label }) => label === null);
		const claim = quoted.claims[at];
		const finding = recorded.check.verdicts
			.flatMap(({ findings }) => findings)
			.find(({ check }) => check === 'derive-unanswered-refusal');
		const verdicts = quoted.claims.map((one, claimAt) => ({
			...(recorded.check.verdicts[0] as (typeof recorded.check.verdicts)[0]),
			file: FILE,
			claim: claimAt,
			line: one.line,
			standings: one.anchors.map(() => null),
			failed: true,
			findings: claimAt === at && finding !== undefined ? [finding] : [],
		}));
		await open({
			readDocument: async () => quoted,
			check: async () => ({ ...recorded.check, verdicts }),
			evidence: async () => ({
				node: 'reach/lower-river',
				label: null,
				passage: null,
				sources: [],
				refusals: [REFUSAL],
			}),
		});
		await choose(claim?.text ?? '');
		expect(evidence().textContent).toContain('has no place for an answer');
		expect(screen.queryByLabelText('Your answer')).toBeNull();
	});
});

const withoutAnswer = (changes: Change[]): Change[] =>
	changes.map((change) => ({
		...change,
		blocks: change.blocks.map((block) =>
			block.kind === 'footnote'
				? {
						...block,
						notes: block.notes.filter(({ kind }) => kind !== 'answer'),
					}
				: block,
		),
	}));
