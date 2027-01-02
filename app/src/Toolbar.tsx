import { toggleMark } from 'prosemirror-commands';
import { redo, redoDepth, undo, undoDepth } from 'prosemirror-history';
import type { Command, EditorState } from 'prosemirror-state';
import type { EditorView } from 'prosemirror-view';
import type { ReactNode } from 'react';
import { Button, Select, Tooltip } from '../../vendor/tsom/design/index.js';
import { isKept } from './claims.ts';
import {
	hasMark,
	isMac,
	MARKS,
	type Style,
	setStyle,
	shown,
	styleOf,
} from './commands.ts';
import { useBarHeight } from './useBarHeight.ts';

const STYLES: { value: string; label: string; style: Style }[] = [
	{ value: 'text', label: 'Text', style: 'text' },
	...[1, 2, 3, 4, 5, 6].map((level) => ({
		value: String(level),
		label: level === 1 ? 'Title' : `Heading ${level}`,
		style: level,
	})),
	{ value: 'quote', label: 'Quotation', style: 'quote' },
];

export function Toolbar({
	view,
	state,
	isDirty,
	onSave,
	canCite,
	onCite,
}: {
	view: EditorView;
	state: EditorState;
	isDirty: boolean;
	onSave: () => void;
	canCite: boolean;
	onCite: () => void;
}) {
	const toolbar = useBarHeight<HTMLDivElement>('--toolbar-height');
	const run = (command: Command) => {
		command(view.state, view.dispatch);
		view.focus();
	};
	const isFixed = isKept(state.selection);
	return (
		<div ref={toolbar} className="ds-row ds-sticky app-toolbar">
			<Select
				size="sm"
				aria-label="Style"
				value={String(styleOf(state) ?? '')}
				disabled={isFixed}
				placeholder="Kept as it is"
				options={STYLES}
				onChange={(event) => {
					const chosen = STYLES.find(
						({ value }) => value === event.target.value,
					);
					if (chosen !== undefined) {
						run(setStyle(chosen.style));
					}
				}}
			/>
			<Tools name="Words">
				{MARKS.map(({ name, sign, type, keys }) => (
					<Tool
						key={name}
						name={name}
						keys={shown(keys)}
						isOn={hasMark(state, type)}
						isOff={isFixed}
						onUse={() => run(toggleMark(type))}
					>
						<span data-sign={name}>{sign}</span>
					</Tool>
				))}
			</Tools>
			<Tooltip content="Find source" position="bottom">
				<Button variant="subtle" size="sm" disabled={!canCite} onClick={onCite}>
					Cite
				</Button>
			</Tooltip>
			<Tools name="Changes">
				<Tool
					name="Undo"
					keys={shown('Mod-z')}
					isOff={undoDepth(state) === 0}
					onUse={() => run(undo)}
				>
					Undo
				</Tool>
				<Tool
					name="Redo"
					keys={shown(isMac ? 'Mod-Shift-z' : 'Mod-y')}
					isOff={redoDepth(state) === 0}
					onUse={() => run(redo)}
				>
					Redo
				</Tool>
			</Tools>
			<div className="ds-row app-save">
				<output className="app-saved">{isDirty ? 'Not saved' : 'Saved'}</output>
				<Tooltip content={shown('Mod-s')} position="bottom">
					<Button size="sm" disabled={!isDirty} onClick={onSave}>
						Save
					</Button>
				</Tooltip>
			</div>
		</div>
	);
}

function Tools({ name, children }: { name: string; children: ReactNode }) {
	return (
		<fieldset aria-label={name} className="app-tools">
			{children}
		</fieldset>
	);
}

function Tool({
	name,
	keys,
	isOn,
	isOff,
	onUse,
	children,
}: {
	name: string;
	keys: string;
	isOn?: boolean;
	isOff: boolean;
	onUse: () => void;
	children: ReactNode;
}) {
	return (
		<Tooltip content={`${name} ${keys}`} position="bottom">
			<Button
				variant="subtle"
				size="sm"
				aria-label={name}
				{...(isOn === undefined ? {} : { 'aria-pressed': isOn })}
				disabled={isOff}
				onClick={onUse}
			>
				{children}
			</Button>
		</Tooltip>
	);
}
