import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { App } from './App.tsx';
import type {
	Checked,
	Claim,
	Engine,
	ManuscriptDocument,
	Setup,
	Suggestions,
} from './engine.ts';
import { recorded, recordedEngine, warned } from './recorded.ts';
import { marked } from './Wording.tsx';

const FILE = 'memo/summer-flow.md';
const FITS =
	'The gage at the outlet moved once, and the move did not change what it reads.';
const DRY =
	'August flow fell by almost a third in thirty years, and the river may be dry by 2060.';
const WHEEL = 'The old mill wheel turned at 12 rpm.';
const memo = recorded.documents[FILE] as ManuscriptDocument;
const answerTo = (sentence: string) =>
	warned[sentence] as Extract<Checked, { kind: 'answer' }>;
const SOFTER = answerTo(DRY).warning?.softer as string;
const CHECK = 'Check the wording';
const USE = 'Use the softer sentence';

const ready: Setup = {
	notice: recorded.notice,
	is_agreed: true,
	is_off: false,
	stopped: null,
	has_key: true,
	place: 'the macOS Keychain',
};
const nothing = () => {};
const panel = () => screen.getByRole('complementary');
const part = () => within(panel()).getByRole('region', { name: 'Wording' });
const says = () => part().textContent ?? '';
const page = () =>
	screen.getByRole('textbox', { name: 'Text of the manuscript' });
const button = (name: string | RegExp) => screen.getByRole('button', { name });
const has = (name: string) => screen.queryByRole('button', { name }) !== null;
/** The keyboard is then at the control, as in a browser. */
const click = (name: string | RegExp) =>
	act(async () => {
		button(name).focus();
		fireEvent.click(button(name));
	});
const claimOf = (sentence: string) =>
	memo.claims.findIndex(({ text }) => text === sentence);
const press = (key: string) =>
	act(async () => void fireEvent.keyDown(page(), { key, ctrlKey: true }));

/** Puts the cursor behind `words`, and types `more` there. */
async function put(words: string, more = '') {
	const walker = document.createTreeWalker(page(), NodeFilter.SHOW_TEXT);
	let text = walker.nextNode() as Text;
	while (!text.data.includes(words)) {
		text = walker.nextNode() as Text;
	}
	const at = text.data.indexOf(words) + words.length;
	for (const step of [
		() => getSelection()?.collapse(text, at),
		() => {
			text.insertData(at, more);
			getSelection()?.collapse(text, at + more.length);
		},
	].slice(0, more === '' ? 1 : 2)) {
		await act(async () => {
			page().focus();
			step();
			document.dispatchEvent(new Event('selectionchange'));
			await new Promise((resolve) => setTimeout(resolve, 30));
		});
	}
}

/** Steps through the evidence to a claim. The cursor stays where it was. */
async function stepTo(claim: number) {
	const isThere = () =>
		panel().textContent?.includes(`Claim ${claim + 1} of`) === true;
	while (!isThere()) {
		await click('Next');
	}
}

async function open(changes: Partial<Engine> = {}) {
	const checkWording = vi.fn<Engine['checkWording']>(
		async (_root, _file, sentence) => answerTo(sentence),
	);
	render(
		<App
			engine={{
				...recordedEngine,
				suggestions: async () => ready,
				checkWording,
				...changes,
			}}
		/>,
	);
	fireEvent.click(button('Open a folder'));
	fireEvent.click(
		await screen.findByRole('button', { name: /The river is lower in summer/ }),
	);
	await screen.findByText(/August flow fell/);
	await act(async () => {});
	return checkWording;
}

it('asks nothing before the writer chooses it, and sends the nodes of each footnote in the sentence', async () => {
	const suggestions = vi.fn(async () => ready);
	const check = await open({ suggestions });
	await stepTo(claimOf(DRY));
	expect(says()).toContain('Ask a model');
	expect(suggestions).not.toHaveBeenCalled();
	expect(check).not.toHaveBeenCalled();
	await click(CHECK);
	expect(check).toHaveBeenCalledTimes(1);
	const [root, file, sentence, cited, cents] = check.mock.calls[0] ?? [];
	expect([root, file, sentence, cents]).toEqual([
		recorded.project.root,
		FILE,
		DRY,
		null,
	]);
	// Its own footnote cites one node. The one before it in the sentence cites another too.
	expect(memo.claims[claimOf(DRY)]?.anchors).toHaveLength(1);
	expect(cited?.map(({ node }) => node)).toEqual([
		'reach/lower-river',
		'gage/outlet',
		'reach/lower-river',
	]);
	expect(Object.keys(cited?.[0] ?? {})).toEqual(['node', 'span']);
});

it('sends nothing of a later footnote with an earlier one', async () => {
	const check = await open();
	await stepTo(claimOf(DRY) - 1);
	await click(CHECK);
	expect(check.mock.calls[0]?.[2]).toBe(
		'August flow fell by almost a third in thirty years,',
	);
	expect(check.mock.calls[0]?.[3]).toHaveLength(2);
});

it.each([{ is_agreed: false }, { has_key: false }])(
	'opens the dialog and sends nothing with %o',
	async (missing) => {
		let setup: Setup = { ...ready, ...missing };
		const check = await open({ suggestions: async () => setup });
		await stepTo(claimOf(FITS));
		await click(CHECK);
		expect(
			screen.getByRole('dialog', { name: 'Suggestions from a model' }),
		).toBeTruthy();
		setup = ready;
		await click('Done');
		expect(check).not.toHaveBeenCalled();
		expect(says()).toContain('Nothing was sent.');
		await click(CHECK);
		expect(check).toHaveBeenCalledTimes(1);
	},
);

it('gives the engine’s reason, and no dialog, when the project lets nothing be sent', async () => {
	const reason = '`.yidam/private-paths` keeps the node `gage/outlet` private';
	await open({
		suggestions: async () => ({ ...ready, has_key: false, stopped: reason }),
		checkWording: async () => {
			throw new Error(reason);
		},
	});
	await stepTo(claimOf(FITS));
	await click(CHECK);
	expect(within(part()).getByRole('alert').textContent).toBe(
		`${reason.replaceAll('`', '')}.`,
	);
	expect(screen.queryByRole('dialog')).toBeNull();
});

it('says that a sentence fits, and whose opinion that is', async () => {
	await open();
	await stepTo(claimOf(FITS));
	await click(CHECK);
	expect(says()).toContain('The model found no words that go too far.');
	expect(says()).toContain('This is a model’s opinion.');
	expect(part().querySelector('mark')).toBeNull();
	// Nobody pays twice for the same words, and the keyboard's place is not lost.
	expect(has(CHECK)).toBe(false);
	expect(document.activeElement).toBe(part());
});

it('shows a warning that looks like no finding of yidam', async () => {
	await open();
	await stepTo(claimOf(DRY));
	await click(CHECK);
	const { warning } = answerTo(DRY);
	expect(
		[...part().querySelectorAll('mark')].map((one) => one.textContent),
	).toEqual(warning?.words);
	expect(part().querySelector('blockquote')?.textContent).toBe(DRY);
	expect(says()).toContain(`The model’s reason: ${warning?.reason}`);
	expect(says()).toContain(SOFTER);
	expect(says()).toContain('yidam does not check the wording.');
	expect(
		part().querySelector('.app-finding, .app-problem, .ds-match'),
	).toBeNull();
	expect(within(part()).queryByRole('alert')).toBeNull();
	// The page does not mark it, because that would look like a failed check.
	expect(page().querySelector('mark')).toBeNull();
	// It stands right above the cited nodes.
	const text = panel().textContent ?? '';
	expect(text.indexOf('Wording')).toBeLessThan(text.indexOf('Standing'));
	expect(text.indexOf('Wording')).toBeGreaterThan(text.indexOf('Tier'));
});

it('offers no softer sentence when the model gave none', async () => {
	await open();
	await stepTo(claimOf(WHEEL));
	await click(CHECK);
	expect(part().querySelectorAll('mark')).toHaveLength(1);
	expect(says()).not.toContain('softer');
	expect(has(USE)).toBe(false);
});

it('asks for a yes to the cost when the nodes are long', async () => {
	const check = vi
		.fn<Engine['checkWording']>()
		.mockResolvedValueOnce({ kind: 'costs', cents: 9 })
		// The nodes grew in between, so the engine asks again.
		.mockResolvedValueOnce({ kind: 'costs', cents: 10 })
		.mockResolvedValue(answerTo(FITS));
	await open({ checkWording: check });
	await stepTo(claimOf(FITS));
	await click(CHECK);
	expect(says()).toContain('This check costs about 9 cents. Nothing was sent.');
	expect(check).toHaveBeenCalledTimes(1);
	await click('Check for about 9 cents');
	expect(says()).toContain('This check costs about 10 cents.');
	await click('Check for about 10 cents');
	expect(says()).toContain('The model found no words that go too far.');
	expect(check.mock.calls.map((call) => call[4])).toEqual([null, 9, 10]);
});

it('never takes a failure for a sentence that fits, and can ask again', async () => {
	const check = vi
		.fn<Engine['checkWording']>()
		.mockRejectedValueOnce(
			'the wording was not checked: the model took too long',
		)
		.mockResolvedValue(answerTo(FITS));
	await open({ checkWording: check });
	await stepTo(claimOf(FITS));
	await click(CHECK);
	expect(within(part()).getByRole('alert').textContent).toBe(
		'The wording was not checked: the model took too long.',
	);
	expect(says()).not.toContain('no words that go too far');
	await click(CHECK);
	expect(within(part()).queryByRole('alert')).toBeNull();
	expect(says()).toContain('The model found no words that go too far.');
});

it('hides an answer when the sentence changes, and shows it again when the words come back', async () => {
	const check = await open();
	await put('dry by 2060');
	await click(CHECK);
	expect(part().querySelector('mark')).not.toBeNull();
	await put('may be dry', ' or low');
	expect(says()).toContain('The sentence has changed since.');
	expect(part().querySelector('mark')).toBeNull();
	await press('z');
	expect(part().querySelector('mark')).not.toBeNull();
	expect(check).toHaveBeenCalledTimes(1);
	await put('may be dry', ' or low');
	check.mockResolvedValue(answerTo(FITS));
	await click(CHECK);
	expect(check.mock.calls[1]?.[2]).toBe(
		DRY.replace('may be dry', 'may be dry or low'),
	);
});

it('keeps the answers while the writer reads another claim, and drops them at “Check again”', async () => {
	const check = await open();
	await stepTo(claimOf(DRY));
	await click(CHECK);
	await click('Next');
	expect(says()).toContain('Ask a model');
	await click('Previous');
	expect(says()).toContain(SOFTER);
	await click('Check again');
	expect(says()).toContain('Ask a model');
	expect(check).toHaveBeenCalledTimes(1);
});

it('puts the softer sentence on the page as one edit, and leaves the footnotes and the claim in hand', async () => {
	const save = vi.fn(recordedEngine.save);
	await open({ save });
	// The cursor is in another claim than the one that the panel shows.
	await put('gage at the outlet moved');
	await stepTo(claimOf(DRY));
	await click(CHECK);
	const before = page().textContent ?? '';
	await click(USE);
	const paragraph = [...page().querySelectorAll('p')].find((one) =>
		one.textContent?.includes('August flow'),
	);
	expect(paragraph?.textContent).toBe(
		`${FITS}gage August flow fell by almost a third in thirty years,flow${SOFTER.slice(SOFTER.indexOf(' and the'))}dry`,
	);
	expect(panel().textContent).toContain(`Claim ${claimOf(DRY) + 1} of`);
	expect(says()).toContain('These are the model’s words now.');
	expect(says()).toContain('They are not in the file until you save.');
	expect(document.activeElement).toBe(part());
	expect(save).not.toHaveBeenCalled();
	// It can be checked like any other sentence, and nothing asks by itself.
	expect(has(CHECK)).toBe(true);
	await click('Save');
	expect(save.mock.calls[0]?.[3]).toEqual(recorded.saves.at(-1)?.changes);
	expect(document.querySelector('.app-saved')?.textContent).toBe('Saved');
	const claims = recorded.saves.at(-1)?.document.claims;
	expect(claims?.[claimOf(DRY)]?.text).toBe(SOFTER);
	expect(claims?.map(({ anchors }) => anchors)).toEqual(
		memo.claims.map(({ anchors }) => anchors),
	);
	await act(async () => page().focus());
	await press('z');
	expect(page().textContent).toBe(before);
});

it('leaves what the writer typed just before when they undo it', async () => {
	await open({ checkWording: async () => answerTo(DRY) });
	// Both edits are in the same place, a moment apart.
	await put('may be dry', ' or low');
	await click(CHECK);
	await click(USE);
	expect(page().textContent).toContain('whether it will keep falling.');
	await press('z');
	expect(page().textContent).toContain('may be dry or low by 2060');
});

it('asks the writer to change words by hand when a footnote or emphasis stands among them', async () => {
	const warning = {
		words: ['turned at 12 rpm'],
		reason: 'The node says nothing of it.',
		softer: 'The old mill wheel turned.',
	};
	await open({
		checkWording: async () => ({ kind: 'answer', warning, read: [] }),
	});
	await stepTo(claimOf(WHEEL));
	await click(CHECK);
	expect(says()).toContain(warning.softer);
	expect(says()).toContain('Change these words by hand.');
	expect(has(USE)).toBe(false);
});

it('runs one request at a time, for both jobs', async () => {
	let give: (answer: Checked) => void = nothing;
	const check = vi.fn(
		() =>
			new Promise<Checked>((resolve) => {
				give = resolve;
			}),
	);
	const suggest = vi.fn<Engine['suggest']>(
		async (): Promise<Suggestions> => ({
			passages: [],
			offered: 1,
			read: [],
			read_in_part: [],
			withheld: [],
		}),
	);
	await open({ checkWording: check, suggest });
	await put('dry by 2060');
	await click(CHECK);
	await click(CHECK);
	expect(says()).toContain('The model is reading.');
	await click('Next');
	await click(CHECK);
	expect(says()).toContain('The model is still busy');
	await click('Cite');
	await click('Suggest');
	expect(panel().textContent).toContain('The model is still busy');
	expect(check).toHaveBeenCalledTimes(1);
	expect(suggest).not.toHaveBeenCalled();
	await act(async () => give(answerTo(DRY)));
	await click('Suggest');
	expect(suggest).toHaveBeenCalledTimes(1);
	expect(panel().textContent).toContain('The model found no support');
	// The answer waited for the writer.
	await click('Cancel');
	await click('Previous');
	expect(says()).toContain(SOFTER);
});

it('drops an answer that comes after “Check again”', async () => {
	let give: (answer: Checked) => void = nothing;
	await open({
		checkWording: () =>
			new Promise<Checked>((resolve) => {
				give = resolve;
			}),
	});
	await stepTo(claimOf(DRY));
	await click(CHECK);
	await click('Check again');
	await act(async () => give(answerTo(DRY)));
	expect(says()).not.toContain(SOFTER);
	expect(has(CHECK)).toBe(true);
});

const changed = (change: (document: ManuscriptDocument) => void) => ({
	readDocument: async () => {
		const document = structuredClone(memo);
		change(document);
		return document;
	},
});
it.each<[string, Partial<Engine>]>([
	[
		'the file cannot be edited',
		changed((document) => {
			document.locked = 'it is a list of claims';
		}),
	],
	[
		'tsom cannot read an anchor of the sentence',
		changed((document) => {
			// The one before it, which supports a part of the same words.
			(document.claims[claimOf(DRY) - 1] as { broken: boolean }).broken = true;
		}),
	],
	[
		'the claim cites nothing',
		changed((document) => {
			(document.claims[claimOf(DRY)] as Claim).anchors = [];
		}),
	],
])('has no place when %s', async (_, changes) => {
	await open(changes);
	await stepTo(claimOf(DRY));
	expect(within(panel()).queryByRole('region', { name: 'Wording' })).toBeNull();
});

it('has no place for a quotation in the text', async () => {
	await open();
	await act(
		async () =>
			void fireEvent.click(
				screen.getByRole('button', { name: /Keep the outlet gage/ }),
			),
	);
	await screen.findByText(/has read the river since 1931/);
	await click('Next');
	expect(panel().textContent).toContain('Claim 1 of');
	expect(within(panel()).queryByRole('region', { name: 'Wording' })).toBeNull();
});

/** The sentence, with what is marked in brackets. */
const strong = (sentence: string, words: string[]) =>
	marked(sentence, words)
		.map(({ text, isStrong }) => (isStrong ? `[${text}]` : text))
		.join('');

it('marks each place of the words, and joins those that overlap', () => {
	expect(strong('It fell and fell.', ['fell'])).toBe('It [fell] and [fell].');
	expect(strong('It fell fast.', ['It fell', 'fell fast'])).toBe(
		'[It fell fast].',
	);
	expect(strong('It fell.', ['rose', ''])).toBe('It fell.');
});
