import { type ReactNode, useRef } from 'react';
import { Button } from '../../vendor/tsom/design/index.js';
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
	onSetUp,
}: {
	engine: Engine;
	root: string;
	file: string;
	/** The sentence as the page has it now. `null` when it is gone. */
	sentence: string | null;
	/** Opens the notice, the consent and the key. */
	onSetUp: () => void;
}) {
	const [asked, ask] = useLoad<Asked>();
	// Each request costs the writer money, so a second click while one runs does nothing.
	const isBusy = useRef(false);
	async function suggest() {
		if (isBusy.current || sentence === null) {
			return;
		}
		isBusy.current = true;
		await ask(async () => {
			const setup = await engine.suggestions(root, file);
			// When the project lets nothing be sent, the engine says why, and no key would change it.
			if (setup.stopped === null && !(setup.is_agreed && setup.has_key)) {
				onSetUp();
				return { sentence, suggestions: null };
			}
			return {
				sentence,
				suggestions: await engine.suggest(root, file, sentence),
			};
		});
		isBusy.current = false;
	}
	return [asked, suggest] as const;
}

/** What a model suggests for the sentence in hand. It has no standing here, because yidam gives that. */
export function SuggestPart({
	restore,
	asked,
	sentence,
	onSuggest,
	onOpen,
}: {
	restore: (passage: Suggested, button: HTMLButtonElement | null) => void;
	asked: Load<Asked>;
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
			<output className="app-said">{saidOf(asked, isSame)}</output>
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
