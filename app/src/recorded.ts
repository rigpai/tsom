import recording from '../example/recorded/engine.json';
import written from '../example/suggestions.json';
import warnings from '../example/warnings.json';
import type {
	Change,
	Checked,
	CheckReport,
	Engine,
	Evidence,
	ManuscriptDocument,
	NodeText,
	Project,
	Search,
	Setup,
	Suggestions,
} from './engine.ts';

interface Recording {
	project: Project;
	documents: Record<string, ManuscriptDocument>;
	check: CheckReport;
	/** By the node, a line break and the quoted words. */
	evidence: Record<string, Evidence>;
	searches: Record<string, Search>;
	nodes: Record<string, NodeText>;
	/** What the engine made of each edit in `app/example/edits.json`. */
	saves: {
		file: string;
		version: string;
		changes: Change[];
		document: ManuscriptDocument;
	}[];
	notice: Setup['notice'];
}

// TypeScript reads each word in a JSON file as any string, so it cannot see that the shapes agree.
export const recorded = recording as unknown as Recording;

/** By the sentence. A person wrote them, and no model was asked. */
export const suggested: Record<string, Suggestions> = written;

/** By the sentence too. They were written for the example, and tsom asked no model for them. */
export const warned = warnings as Record<string, Checked>;

async function find<T>(
	answers: Record<string, T>,
	key: string,
	reason: string,
): Promise<T> {
	const answer = answers[key];
	if (answer === undefined) {
		throw new Error(reason);
	}
	return answer;
}

/** The same text for two values that differ only in the order of their keys. */
const inOrder = (value: unknown) =>
	JSON.stringify(value, (_, one: unknown) => {
		if (typeof one !== 'object' || one === null || Array.isArray(one)) {
			return one;
		}
		const entries = Object.entries(one);
		entries.sort();
		return Object.fromEntries(entries);
	});

/** Stands in for the consent and the key. It keeps no key that it gets, and it asks no provider. */
export function pretendSuggestions(): Pick<
	Engine,
	| 'suggestions'
	| 'agree'
	| 'keepKey'
	| 'takeKeyAway'
	| 'testKey'
	| 'suggest'
	| 'checkWording'
	| 'openLink'
> {
	let isAgreed = false;
	let hasKey = false;
	return {
		suggestions: async () => ({
			notice: recorded.notice,
			is_agreed: isAgreed,
			is_off: false,
			stopped: null,
			has_key: hasKey,
			place: 'a stand-in for the system’s store',
		}),
		agree: async (_root, next) => {
			isAgreed = next;
		},
		keepKey: async () => {
			hasKey = true;
		},
		takeKeyAway: async () => {
			hasKey = false;
		},
		testKey: async () => {
			throw new Error('the browser example asks no provider');
		},
		suggest: async (_root, _file, sentence) => {
			if (!isAgreed || !hasKey) {
				throw new Error('there is no consent or no key');
			}
			return find(
				suggested,
				sentence,
				'the browser example asks no model, and `app/example/suggestions.json` has no answer for this sentence',
			);
		},
		checkWording: async (_root, _file, sentence) => {
			if (!isAgreed || !hasKey) {
				throw new Error('there is no consent or no key');
			}
			return find(
				warned,
				sentence,
				'the browser example asks no model, and `app/example/warnings.json` has no answer for this sentence',
			);
		},
		openLink: async (at) => {
			window.open(recorded.notice.links[at]?.address, '_blank', 'noopener');
		},
	};
}

/** Says what the engine said of `app/example`, so that the page works in a browser and in its tests. */
export const recordedEngine: Engine = {
	chooseFolder: async () => recorded.project.root,
	openProject: async () => recorded.project,
	readDocument: (_root, file) =>
		find(
			recorded.documents,
			file,
			`no work in tsom.toml names \`${file}\`, so tsom does not open it`,
		),
	check: async () => recorded.check,
	evidence: (_root, node, span) =>
		find(
			recorded.evidence,
			`${node}\n${span}`,
			`\`${node}\` is not in the recording`,
		),
	search: (_root, query) =>
		find(
			recorded.searches,
			query,
			'The recording does not hold this search. It holds those in `app/example/searches.json`.',
		),
	readNode: (_root, node) =>
		find(recorded.nodes, node, `\`${node}\` is not in the recording`),
	save: async (_root, file, version, changes) => {
		const asked = inOrder([file, version, changes]);
		const answer = recorded.saves.find(
			(save) => inOrder([save.file, save.version, save.changes]) === asked,
		);
		if (answer === undefined) {
			throw new Error('The recording does not hold this change.');
		}
		return answer.document;
	},
	...pretendSuggestions(),
	holdWindow: async () => {},
};
