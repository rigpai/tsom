import {
	baseKeymap,
	chainCommands,
	exitCode,
	toggleMark,
} from 'prosemirror-commands';
import { redo, undo } from 'prosemirror-history';
import { keymap } from 'prosemirror-keymap';
import type { MarkType } from 'prosemirror-model';
import { type Command, type EditorState, Plugin } from 'prosemirror-state';
import { findWrapping, liftTarget } from 'prosemirror-transform';
import { isKept } from './claims.ts';
import { schema } from './schema.ts';

/** What a block can be. A number is the level of a heading. */
export type Style = 'text' | 'quote' | number;

/** What the writer's place is in, or `null` when no style fits it. */
export function styleOf({ selection }: EditorState): Style | null {
	if (isKept(selection)) {
		return null;
	}
	const { $from } = selection;
	if ($from.depth > 0 && $from.node(1).type === schema.nodes.quote) {
		return 'quote';
	}
	const { type, attrs } = $from.parent;
	return type === schema.nodes.heading
		? (attrs['level'] as number)
		: type === schema.nodes.paragraph
			? 'text'
			: null;
}

/** Each step keeps the words where they are, so that an undo and the claims do too. */
export function setStyle(style: Style): Command {
	return (state, dispatch) => {
		if (isKept(state.selection)) {
			return false;
		}
		const { tr } = state;
		const blocks = () => tr.selection.$from.blockRange(tr.selection.$to);
		const now = blocks();
		if (now === null || style === styleOf(state)) {
			return false;
		}
		if (now.parent.type === schema.nodes.quote) {
			const target = liftTarget(now);
			if (target !== null) {
				tr.lift(now, target);
			}
		}
		const { from, to } = tr.selection;
		if (typeof style === 'number') {
			tr.setBlockType(from, to, schema.nodes.heading, { level: style });
		} else {
			tr.setBlockType(from, to, schema.nodes.paragraph);
		}
		if (style === 'quote') {
			const range = blocks();
			const wrapping = range && findWrapping(range, schema.nodes.quote);
			if (!range || !wrapping) {
				return false;
			}
			tr.wrap(range, wrapping);
		}
		dispatch?.(tr.scrollIntoView());
		return true;
	};
}

export interface MarkStyle {
	name: string;
	/** What the button shows. */
	sign: string;
	type: MarkType;
	/** As the editor's keymap names it. */
	keys: string;
}

export const MARKS: MarkStyle[] = [
	{ name: 'Bold', sign: 'B', type: schema.marks.strong, keys: 'Mod-b' },
	{ name: 'Italic', sign: 'I', type: schema.marks.emphasis, keys: 'Mod-i' },
	{
		name: 'Strikethrough',
		sign: 'S',
		type: schema.marks.strikethrough,
		keys: 'Mod-Shift-x',
	},
	{ name: 'Code', sign: 'Code', type: schema.marks.code, keys: 'Mod-e' },
];

export function hasMark(state: EditorState, type: MarkType): boolean {
	const { from, to, empty, $from } = state.selection;
	return empty
		? type.isInSet(state.storedMarks ?? $from.marks()) !== undefined
		: state.doc.rangeHasMark(from, to, type);
}

const breakLine: Command = (state, dispatch) => {
	// In the file a heading is one line.
	if (state.selection.$from.parent.type === schema.nodes.paragraph) {
		dispatch?.(
			state.tr
				.replaceSelectionWith(schema.node('break'), true)
				.scrollIntoView(),
		);
	}
	return true;
};

export const isMac = /Mac/.test(navigator.platform);

/** How the computer's own menus write some keys. */
export const shown = (keys: string) =>
	isMac
		? keys
				.replace('Mod-', '⌘')
				.replace(/(.*)Shift-/, '⇧$1')
				.replace(/.$/, (letter) => letter.toUpperCase())
		: keys
				.replace('Mod', 'Ctrl')
				.replaceAll('-', '+')
				.replace(/.$/, (letter) => letter.toUpperCase());

export const keys: Plugin[] = [
	keymap({
		'Mod-z': undo,
		'Mod-Shift-z': redo,
		'Mod-y': redo,
		'Shift-Enter': chainCommands(exitCode, breakLine),
		...Object.fromEntries(
			MARKS.map((mark) => [mark.keys, toggleMark(mark.type)]),
		),
	}),
	keymap(baseKeymap),
	new Plugin({
		props: {
			// A letter typed on a chosen anchor would take its place. The Delete key still does what it says.
			handleTextInput: (view) => isKept(view.state.selection),
			handleDOMEvents: {
				// The Edit menu asks the web view for an undo, and the web view knows nothing of the editor's.
				beforeinput: (view, event) => {
					const command = { historyUndo: undo, historyRedo: redo }[
						event.inputType
					];
					if (command === undefined) {
						return false;
					}
					event.preventDefault();
					command(view.state, view.dispatch);
					return true;
				},
			},
		},
	}),
];
