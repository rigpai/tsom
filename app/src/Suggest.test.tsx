import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { App } from './App.tsx';
import { flat } from './citing.ts';
import type { Engine, Setup, Suggestions } from './engine.ts';
import { recorded, recordedEngine, suggested } from './recorded.ts';

const SENTENCE = 'The lake drains to the mill through nine miles of river.';
const FILE = 'memo/summer-flow.md';
const answer = suggested[SENTENCE] as Suggestions;
const first = answer.passages[0] as Suggestions['passages'][0];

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
const button = (name: string | RegExp) => screen.getByRole('button', { name });
const click = (name: string | RegExp) =>
	act(async () => void fireEvent.click(button(name)));
const passages = () =>
	within(panel())
		.queryAllByRole('list', { name: 'Suggested passages' })
		.flatMap((list) => within(list).getAllByRole('button'));
const picked = () =>
	screen.queryByLabelText<HTMLTextAreaElement>('The words to cite')?.value;

/** Puts the cursor behind `words`, or selects them. */
const select = (words: string, isAll = false) =>
	act(async () => {
		const page = screen.getByRole('textbox', {
			name: 'Text of the manuscript',
		});
		const walker = document.createTreeWalker(page, NodeFilter.SHOW_TEXT);
		let text = walker.nextNode() as Text;
		while (!text.data.includes(words)) {
			text = walker.nextNode() as Text;
		}
		const at = text.data.indexOf(words);
		page.focus();
		const end = at + words.length;
		getSelection()?.setBaseAndExtent(text, isAll ? at : end, text, end);
		document.dispatchEvent(new Event('selectionchange'));
		await new Promise((resolve) => setTimeout(resolve, 30));
	});

/** Opens the memo, and chooses to cite its first sentence. */
async function cite(changes: Partial<Engine> = {}) {
	const suggest = vi.fn<Engine['suggest']>(async () => answer);
	render(
		<App
			engine={{
				...recordedEngine,
				suggestions: async () => ready,
				suggest,
				...changes,
			}}
		/>,
	);
	fireEvent.click(button('Open a folder'));
	fireEvent.click(
		await screen.findByRole('button', { name: /The river is lower in summer/ }),
	);
	await screen.findAllByText('The check failed this claim.');
	await select('The lake');
	await click('Cite');
	return suggest;
}

it('asks nothing before the writer chooses it', async () => {
	const suggestions = vi.fn(async () => ready);
	const suggest = await cite({ suggestions });
	expect(panel().textContent).toContain('Ask a model');
	expect(suggestions).not.toHaveBeenCalled();
	expect(suggest).not.toHaveBeenCalled();
	await click('Suggest');
	expect(suggest.mock.calls).toEqual([[recorded.project.root, FILE, SENTENCE]]);
});

it.each([{ is_agreed: false }, { has_key: false }])(
	'opens the dialog and sends nothing with %o',
	async (missing) => {
		let setup: Setup = { ...ready, ...missing };
		const suggest = await cite({ suggestions: async () => setup });
		await click('Suggest');
		expect(
			screen.getByRole('dialog', { name: 'Suggestions from a model' }),
		).toBeTruthy();
		setup = ready;
		await click('Done');
		// The dialog does not go on by itself.
		expect(suggest).not.toHaveBeenCalled();
		expect(panel().textContent).toContain('Nothing was sent.');
		await click('Suggest');
		expect(suggest).toHaveBeenCalledTimes(1);
		expect(passages()).toHaveLength(2);
	},
);

it('gives the engine’s reason, and no dialog, when the project lets nothing be sent', async () => {
	const reason = '`.yidam/private-paths` keeps this file private';
	await cite({
		suggestions: async () => ({ ...ready, has_key: false, stopped: reason }),
		suggest: async () => {
			throw new Error(reason);
		},
	});
	await click('Suggest');
	expect(within(panel()).getByRole('alert').textContent).toBe(
		`${reason.replaceAll('`', '')}.`,
	);
	expect(screen.queryByRole('dialog')).toBeNull();
	expect(passages()).toEqual([]);
});

it('says in one sentence why a model gave nothing, and can ask again', async () => {
	const suggest = vi
		.fn<Engine['suggest']>()
		.mockRejectedValueOnce('there is no suggestion: the model took too long')
		.mockResolvedValue(answer);
	await cite({ suggest });
	await click('Suggest');
	expect(within(panel()).getByRole('alert').textContent).toBe(
		'There is no suggestion: the model took too long.',
	);
	await click('Suggest');
	expect(within(panel()).queryByRole('alert')).toBeNull();
	expect(passages()).toHaveLength(2);
});

it('shows each passage above yidam’s results, and says whose words are whose', async () => {
	await cite();
	await click('Suggest');
	expect(passages().map((one) => one.textContent)).toEqual(
		answer.passages.map(
			({ span, label, node, reason }) =>
				`${flat(span)}${label}${node}The model’s reason: ${reason}`,
		),
	);
	const [lists, text] = [
		within(panel()).getAllByRole('list'),
		panel().textContent ?? '',
	];
	expect(lists.map((list) => list.getAttribute('aria-label'))).toEqual([
		'Suggested passages',
		'Nodes',
	]);
	expect(text).toContain('suggests 2 passages from the 3 nodes that yidam');
	expect(text).toContain('yidam checks what you cite, once you save.');
});

it('cites a suggestion through its node, as the writer picks it', async () => {
	const save = vi.fn(recordedEngine.save);
	await cite({ save });
	await click('Suggest');
	await act(async () => void fireEvent.click(passages()[0] as HTMLElement));
	expect(picked()).toBe(flat(first.span));
	expect(document.activeElement).toBe(
		screen.getByLabelText('The words to cite'),
	);
	// The words stand below their own paragraph, before the rest of the node.
	const text = panel().textContent ?? '';
	expect(text.indexOf('The words to cite')).toBeLessThan(
		text.indexOf('In August its mean flow'),
	);
	// Nothing is on the page before the writer says so.
	expect(document.querySelector('.app-saved')?.textContent).toBe('Saved');
	expect(passages()).toEqual([]);
	await click('Cite in a footnote');
	await click('Save');
	const sent = JSON.stringify(save.mock.calls[0]?.[3]);
	expect(sent).toContain(JSON.stringify(first.span));
	for (const { reason } of answer.passages) {
		expect(sent).not.toContain(reason);
	}
});

it('lets the writer pick other words, or go back', async () => {
	await cite();
	await click('Suggest');
	await act(async () => void fireEvent.click(passages()[0] as HTMLElement));
	await click(/^The lower river runs nine miles/);
	expect(picked()).toBeUndefined();
	await click(/^In August its mean flow/);
	expect(picked()).toMatch(/^In August/);
	expect(panel().textContent).toContain('The node refuses');
	await click('Back to the results');
	expect(passages()).toHaveLength(2);
	expect(document.activeElement).toBe(passages()[0]);
	// A node of yidam's results opens with nothing picked.
	await act(
		async () =>
			void fireEvent.click(
				within(screen.getByRole('list', { name: 'Nodes' })).getByRole(
					'button',
					{ name: /^The lower river/ },
				),
			),
	);
	expect(picked()).toBeUndefined();
	expect(panel().textContent).not.toContain('The node has changed');
});

it('picks nothing in a node that has changed since', async () => {
	await cite({
		readNode: async (root, name) => {
			const node = structuredClone(await recordedEngine.readNode(root, name));
			const piece = node.passages[0]?.pieces[0];
			if (piece) {
				piece.text = 'The lower river runs ten miles.';
			}
			return node;
		},
	});
	await click('Suggest');
	await act(async () => void fireEvent.click(passages()[0] as HTMLElement));
	expect(picked()).toBeUndefined();
	expect(within(panel()).getByRole('alert').textContent).toContain(
		'The node has changed',
	);
});

it('throws a suggestion away when its sentence changes, and sends the new one', async () => {
	const suggest = await cite();
	await click('Suggest');
	expect(passages()).toHaveLength(2);
	await act(async () => void fireEvent.click(passages()[0] as HTMLElement));
	await select('nine miles', true);
	await act(async () => {
		const clipboardData = {
			getData: (kind: string) => (kind === 'text/plain' ? 'ten miles' : ''),
			types: ['text/plain'],
			files: [],
			items: [],
		};
		fireEvent.paste(
			screen.getByRole('textbox', { name: 'Text of the manuscript' }),
			{ clipboardData },
		);
	});
	await click('Back to the results');
	expect(passages()).toEqual([]);
	expect(document.activeElement).toBe(screen.getByRole('searchbox'));
	expect(panel().textContent).toContain('The sentence has changed since.');
	await click('Suggest');
	expect(suggest.mock.calls[1]?.[2]).toBe(SENTENCE.replace('nine', 'ten'));
});

it('asks once while the model reads, and the writer can go on', async () => {
	let give: (answer: Suggestions) => void = nothing;
	const suggest = vi.fn(
		() =>
			new Promise<Suggestions>((resolve) => {
				give = resolve;
			}),
	);
	await cite({ suggest });
	await click('Suggest');
	await click('Suggest');
	expect(suggest).toHaveBeenCalledTimes(1);
	expect(panel().textContent).toContain('The model is reading.');
	await click(/^The outlet gage/);
	await act(async () => give(answer));
	expect(panel().textContent).toContain('The model suggests 2 passages');
	// They wait behind the node that the writer is reading.
	expect(passages()).toEqual([]);
	await click('Back to the results');
	expect(passages()).toHaveLength(2);
	await click('Suggest');
	expect(suggest).toHaveBeenCalledTimes(2);
});

const none: Suggestions = {
	passages: [],
	offered: 1,
	read: [],
	read_in_part: [],
	withheld: [],
};
it.each([
	[none, 'The model found no support in the 1 node that yidam found.'],
	[{ ...none, offered: 0 }, 'yidam found nothing to send, so no model'],
	[
		{ ...none, withheld: ['gage/a', 'gage/b'] },
		'Private, so not sent to the model: gage/a, gage/b',
	],
	[
		{ ...none, read: ['gage/a'], read_in_part: ['gage/a'] },
		'so the model read only what yidam found there: gage/a',
	],
])('says what the model did not see or find', async (found, expected) => {
	await cite({ suggest: async () => found });
	await click('Suggest');
	expect(panel().textContent).toContain(expected);
	// yidam's results stay.
	expect(screen.getByRole('list', { name: 'Nodes' })).toBeTruthy();
});
