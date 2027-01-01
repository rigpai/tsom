import recording from '../example/recorded/engine.json';
import type {
	CheckReport,
	Engine,
	Evidence,
	ManuscriptDocument,
	Project,
} from './engine.ts';

interface Recording {
	project: Project;
	documents: Record<string, ManuscriptDocument>;
	check: CheckReport;
	/** By the node, a line break and the quoted words. */
	evidence: Record<string, Evidence>;
}

// TypeScript reads each word in a JSON file as any string, so it cannot see that the shapes agree.
export const recorded = recording as unknown as Recording;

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
};
