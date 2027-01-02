import { type ReactNode, useRef, useState } from 'react';
import { Button } from '../../vendor/tsom/design/index.js';
import { type Alone, BUSY } from './asking.ts';
import { flat } from './citing.ts';
import type { Engine, Suggested, Suggestions } from './engine.ts';
import { type Load, useLoad } from './load.ts';
import { Words } from './Suggestions.tsx';

/** What came of a request, and the sentence that it was about. */
interface Asked {
	sentence: string;
	/** `null` when nothing was asked, because the writer has not agreed or has given no key. */
	suggestions: Suggestions | null;
}

/** The last request, and what makes another. */
export function useSuggestions({
	engine,
	root,
	file,
	sentence,
	alone,
	onSetUp,
}: {
	engine: Engine;
	root: string;
	file: string;
	alone: Alone;
	/** The sentence as the page has it now. `null` when it is gone. */
	sentence: string | null;
	/** Opens the notice, the consent and the key. */
	onSetUp: () => void;
}) {
	const [asked, ask] = useLoad<Asked>();
	const isMine = useRef(false);
	/** Whether the last click did nothing, because the model is busy with something else. */
	const [isBusy, setBusy] = useState(false);
	async function suggest() {
		if (sentence === null) {
			return;
		}
		const hasAsked = await alone(async () => {
			isMine.current = true;
			setBusy(false);
			await ask(() => request(sentence));
			isMine.current = false;
		});
		// A second click while the first one's request runs does nothing.
		setBusy(!hasAsked && !isMine.current);
	}
	async function request(words: string): Promise<Asked> {
		const setup = await engine.suggestions(root, file);
		// When the project lets nothing be sent, the engine says why, and no key would change it.
		if (setup.stopped === null && !(setup.is_agreed && setup.has_key)) {
			onSetUp();
			return { sentence: words, suggestions: null };
		}
		return {
			sentence: words,
			suggestions: await engine.suggest(root, file, words),
		};
	}
	return [asked, suggest, isBusy] as const;
}

/** What a model suggests for the sentence in hand. It has no standing here, because yidam gives that. */
export function SuggestPart({
	restore,
	asked,
	isBusy,
	sentence,
	onSuggest,
	onOpen,
}: {
	restore: (passage: Suggested, button: HTMLButtonElement | null) => void;
	asked: Load<Asked>;
	isBusy: boolean;
	sentence: string | null;
	onSuggest: () => void;
	/** Opens the node that holds a passage. `null` while the panel shows another node. */
	onOpen: ((passage: Suggested) => void) | null;
}) {
	const isSame = asked.state === 'ready' && asked.value.sentence === sentence;
	const found = isSame ? asked.value.suggestions : null;
	return (
		<section className="app-suggest" aria-label="Suggestions from a model">
			<div className="ds-row">
				{/* It stays enabled while the model reads, because a disabled one loses the writer's place. */}
				<Button variant="ghost" size="sm" onClick={onSuggest}>
					Suggest
				</Button>
			</div>
			<output className="app-said">
				{isBusy ? BUSY : saidOf(asked, isSame)}
			</output>
			{asked.state === 'failed' && (
				<p role="alert" className="app-problem">
					<Words>{`${asked.reason.charAt(0).toUpperCase()}${asked.reason.slice(1)}.`}</Words>
				</p>
			)}
			{found !== null && (
				<>
					{onOpen !== null && found.passages.length > 0 && (
						<ol className="app-hits" aria-label="Suggested passages">
							{found.passages.map((passage) => (
								<li
									key={`${passage.node} ${passage.passage} ${passage.from} ${passage.to}`}
								>
									<button
										ref={(button) => restore(passage, button)}
										type="button"
										onClick={() => onOpen(passage)}
									>
										<span className="app-suggested">{flat(passage.span)}</span>
										<strong>{passage.label ?? passage.node}</strong>
										<span className="app-node">{passage.node}</span>
										<span className="app-reason">
											The model’s reason: {passage.reason}
										</span>
									</button>
								</li>
							))}
						</ol>
					)}
					<Nodes of={found.read_in_part}>
						Too long to read whole, so the model read only what yidam found
						there:
					</Nodes>
					<Nodes of={found.withheld}>Private, so not sent to the model:</Nodes>
				</>
			)}
		</section>
	);
}

function Nodes({ of, children }: { of: string[]; children: ReactNode }) {
	return (
		of.length > 0 && (
			<p className="app-reason">
				{children} <span className="app-node">{of.join(', ')}</span>
			</p>
		)
	);
}

function saidOf(asked: Load<Asked>, isSame: boolean): string {
	switch (asked.state) {
		case 'none':
			return 'Ask a model for words that support the sentence.';
		case 'loading':
			return 'The model is reading.';
		case 'failed':
			return '';
		case 'ready': {
			const { suggestions } = asked.value;
			if (suggestions === null) {
				return 'Nothing was sent. Once you have agreed and given a key, choose Suggest again.';
			}
			if (!isSame) {
				return 'The sentence has changed since. Choose Suggest again.';
			}
			const { passages, offered } = suggestions;
			if (offered === 0) {
				return 'yidam found nothing to send, so no model was asked.';
			}
			const from = `the ${count(offered, 'node')} that yidam found`;
			return passages.length === 0
				? `The model found no support in ${from}.`
				: `The model suggests ${count(passages.length, 'passage')} from ${from}. yidam checks what you cite, once you save.`;
		}
	}
}

const count = (many: number, thing: string) =>
	`${many} ${thing}${many === 1 ? '' : 's'}`;
