import type {
	CheckReport,
	Finding,
	ManuscriptDocument,
	Verdict,
} from './engine.ts';

/** The verdict on each claim of the document, or `null` when the check read another text of the file. */
export function verdictsOf(
	report: CheckReport,
	document: ManuscriptDocument,
): Verdict[] | null {
	const verdicts = report.verdicts.filter(
		(verdict) => verdict.file === document.file,
	);
	const isSame =
		verdicts.length === document.claims.length &&
		verdicts.every((verdict, at) => {
			const claim = document.claims[at];
			return (
				verdict.claim === at &&
				verdict.line === claim?.line &&
				verdict.standings.length === claim.anchors.length
			);
		});
	return isSame ? verdicts : null;
}

/** The findings that stand at no claim, such as a section that a destination requires. */
export function findingsOfFile(report: CheckReport, file: string): Finding[] {
	const atClaims = new Set(
		report.verdicts.flatMap((verdict) => verdict.findings.map(keyOf)),
	);
	return report.findings.filter(
		(finding) => finding.file === file && !atClaims.has(keyOf(finding)),
	);
}

/** How many claims of a file failed. */
export function failingIn(report: CheckReport, file: string): number {
	return report.verdicts.filter(
		(verdict) => verdict.file === file && verdict.failed,
	).length;
}

function keyOf(finding: Finding): string {
	return JSON.stringify([
		finding.file,
		finding.line,
		finding.check,
		finding.message,
	]);
}
