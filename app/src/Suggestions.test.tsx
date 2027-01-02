import {
	act,
	fireEvent,
	render,
	screen,
	waitFor,
	within,
} from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { App } from './App.tsx';
import type { Engine, Setup } from './engine.ts';
import { pretendSuggestions, recorded, recordedEngine } from './recorded.ts';

const KEY = 'sk-ant-made-up';

/** An engine that refuses, with this reason. */
const refuse = (reason: string) => async () => {
	throw new Error(reason);
};

const dialog = () => within(screen.getByRole('dialog'));
const consent = () => dialog().getByRole<HTMLInputElement>('checkbox');

/** Opens the recorded project, and then the dialog. */
async function open(changes: Partial<Engine> = {}) {
	const engine: Engine = {
		...recordedEngine,
		...pretendSuggestions(),
		...changes,
	};
	render(<App engine={engine} />);
	fireEvent.click(screen.getByRole('button', { name: 'Open a folder' }));
	await screen.findByRole('article');
	fireEvent.click(screen.getByRole('button', { name: 'Suggestions' }));
	await screen.findByRole('dialog', { name: 'Suggestions from a model' });
	return engine;
}

/** A project that stands so, whatever the writer does. */
const standing = (changes: Partial<Setup>): Partial<Engine> => ({
	suggestions: async () => ({
		notice: recorded.notice,
		is_agreed: false,
		is_off: false,
		stopped: null,
		has_key: false,
		place: 'the macOS Keychain',
		...changes,
	}),
});

it('asks nothing about suggestions until the writer does', async () => {
	const suggestions = vi.fn(recordedEngine.suggestions);
	render(<App engine={{ ...recordedEngine, suggestions }} />);
	fireEvent.click(screen.getByRole('button', { name: 'Open a folder' }));
	await screen.findByRole('article');
	expect(suggestions).not.toHaveBeenCalled();
});

it('shows every word of the notice before the switch, which starts off', async () => {
	await open();
	await dialog().findByRole('checkbox');
	const words = screen.getByRole('dialog').textContent ?? '';
	let last = 0;
	for (const paragraph of recorded.notice.says) {
		const at = words.indexOf(paragraph.replaceAll('`', ''));
		expect(at).toBeGreaterThan(last);
		last = at;
	}
	expect(words.indexOf('Allow suggestions in')).toBeGreaterThan(last);
	expect(consent().checked).toBe(false);
});

it('gives the consent to the engine, and takes it back', async () => {
	const pretend = pretendSuggestions();
	const agree = vi.fn(pretend.agree);
	await open({ ...pretend, agree });
	fireEvent.click(await dialog().findByRole('checkbox'));
	await waitFor(() => expect(consent().checked).toBe(true));
	fireEvent.click(consent());
	await waitFor(() => expect(consent().checked).toBe(false));
	expect(agree.mock.calls).toEqual([
		[recorded.project.root, true],
		[recorded.project.root, false],
	]);
});

it('leaves the switch off when the engine does not keep the consent', async () => {
	await open({ agree: refuse('settings.json could not be written') });
	fireEvent.click(await dialog().findByRole('checkbox'));
	await dialog().findByText(/settings.json could not be written/);
	expect(consent().checked).toBe(false);
});

it('says that tsom.toml turns suggestions off, and takes no consent', async () => {
	await open(standing({ is_off: true, stopped: 'The engine says why.' }));
	const off = await dialog().findByText(/for everyone who/);
	expect(off.textContent).toContain('suggestions = false');
	expect(consent().disabled).toBe(true);
});

it('lets the writer take a consent back where tsom.toml turned suggestions off', async () => {
	await open(standing({ is_off: true, stopped: 'Off.', is_agreed: true }));
	await dialog().findByRole('checkbox');
	expect(consent().disabled).toBe(false);
});

it('says that the open document is private, and still takes a consent', async () => {
	await open(standing({ stopped: '`memo/a.md` is private' }));
	await dialog().findByText('memo/a.md');
	expect(consent().disabled).toBe(false);
});

it('asks about the document that is open', async () => {
	const suggestions = vi.fn(pretendSuggestions().suggestions);
	await open({ suggestions });
	const file = recorded.project.works[0]?.files[0]?.file;
	expect(suggestions).toHaveBeenCalledWith(recorded.project.root, file);
});

it('sends the key once, and shows it nowhere after that', async () => {
	const pretend = pretendSuggestions();
	const answer = vi.fn<() => void>();
	const answered = new Promise<void>((resolve) => {
		answer.mockImplementation(resolve);
	});
	const keepKey = vi.fn(async (key: string) => {
		await answered;
		await pretend.keepKey(key);
	});
	await open({ ...pretend, keepKey });
	const field = await dialog().findByLabelText<HTMLInputElement>('Key');
	expect(field.type).toBe('password');
	fireEvent.change(field, { target: { value: KEY } });
	fireEvent.click(dialog().getByRole('button', { name: 'Keep the key' }));
	// Before the engine has answered.
	expect(field.value).toBe('');
	await act(async () => answer());
	await dialog().findByText('The key is kept.');
	expect(keepKey.mock.calls).toEqual([[KEY]]);
	expect(dialog().queryByLabelText('Key')).toBeNull();
	expect(document.documentElement.outerHTML).not.toContain(KEY);
	// The writer's place stays in the dialog, where the button was.
	expect(document.activeElement?.textContent).toContain('tsom has a key');
});

it('keeps no empty key', async () => {
	const keepKey = vi.fn(async () => {});
	await open({ keepKey });
	const field = await dialog().findByLabelText('Key');
	fireEvent.change(field, { target: { value: '  ' } });
	fireEvent.submit(field);
	expect(keepKey).not.toHaveBeenCalled();
});

it('empties the field of a key that the engine refuses, and says why', async () => {
	await open({ keepKey: refuse('it cannot be a key') });
	const field = await dialog().findByLabelText<HTMLInputElement>('Key');
	fireEvent.change(field, { target: { value: KEY } });
	fireEvent.submit(field);
	await dialog().findByText(/it cannot be a key/);
	expect(document.documentElement.outerHTML).not.toContain(KEY);
	expect(dialog().getByLabelText<HTMLInputElement>('Key').value).toBe('');
});

it('tests the key only when the writer asks, and says what it does not show', async () => {
	const testKey = vi.fn(async () => {});
	await open({ ...standing({ has_key: true }), testKey });
	const test = await dialog().findByRole('button', { name: 'Test the key' });
	expect(testKey).not.toHaveBeenCalled();
	fireEvent.click(test);
	await dialog().findByText(/Anthropic takes the key.*has credit/);
	expect(testKey).toHaveBeenCalledTimes(1);
});

it('gives the reason when the provider does not take the key', async () => {
	await open({
		...standing({ has_key: true }),
		testKey: refuse('the provider does not accept the key'),
	});
	fireEvent.click(
		await dialog().findByRole('button', { name: 'Test the key' }),
	);
	await dialog().findByText(/the provider does not accept the key/);
	expect(dialog().queryByText(/Anthropic takes the key/)).toBeNull();
});

it('takes the key away, and asks for one again', async () => {
	const pretend = pretendSuggestions();
	await pretend.keepKey(KEY);
	await open(pretend);
	fireEvent.click(
		await dialog().findByRole('button', { name: 'Take the key away' }),
	);
	await dialog().findByLabelText('Key');
	await dialog().findByText(/no longer has the key/);
});

it('opens a link of the notice by its place, and leaves no address on the page', async () => {
	const openLink = vi.fn(async () => {});
	await open({ openLink });
	for (const [at, { text }] of recorded.notice.links.entries()) {
		fireEvent.click(await dialog().findByRole('button', { name: `${text} ↗` }));
		expect(openLink).toHaveBeenLastCalledWith(at);
	}
	expect(screen.getByRole('dialog').querySelector('a')).toBeNull();
});

it('takes neither a key nor a consent when the engine cannot say how things stand', async () => {
	await open({
		suggestions: refuse('the macOS Keychain does not answer'),
	});
	const alert = await dialog().findByRole('alert');
	expect(alert.textContent).toContain('the macOS Keychain does not answer');
	expect(dialog().queryByRole('checkbox')).toBeNull();
	expect(dialog().queryByLabelText('Key')).toBeNull();
});
