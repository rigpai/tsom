import {
	act,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { App } from './App.tsx';
import type { Change, Engine, ManuscriptDocument } from './engine.ts';
import { recorded, recordedEngine } from './recorded.ts';

const FILE = 'memo/summer-flow.md';
const MEMO = /The river is lower in summer/;
const button = (name: string | RegExp) => screen.getByRole('button', { name });
const page = () => screen.getByRole('textbox');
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
		await act(async () => {
			fireEvent.click(within(alert).getByRole('button'));
		});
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
