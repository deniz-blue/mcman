<script setup lang="ts">
import {
	Circle,
	CircleX,
	Diamond,
	Fence,
	FileArchive,
	FileDown,
	FileImage,
	FileText,
	Folder as FolderIcon,
	Square,
	Star,
	Terminal,
	Triangle,
} from "@lucide/vue";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Component } from "vue";
import { data as code } from "./code.data";
import { entryLines, steps, type Entry, type Folder, type Output } from "./steps";
import { routeWires, type Wire, type WirePath } from "./wires";

const props = defineProps<{ step: number }>();
const step = steps[props.step - 1];

const shapes: Record<Entry, Component> = {
	lithium: Circle,
	modmenu: Triangle,
	graves: Square,
	files: Diamond,
	luckperms: Star,
};

const blocks: { group?: string; dir?: string }[] = [];
const lines = code[props.step - 1].map((line) => {
	const group = line.source.match(/^group (\S+)/)?.[1];
	const dir = line.source.match(/^dir (\S+)/)?.[1];
	const outer = blocks.at(-1) ?? {};

	if (group) blocks.push({ group, dir: outer.dir });
	if (dir) blocks.push({ group: outer.group, dir: `${outer.dir ?? ""}${dir}/` });

	const inside = blocks.at(-1) ?? {};
	if (line.source === "}") blocks.pop();

	return {
		...line,
		group: inside.group,
		dir: inside.dir,
		opensDir: dir ? inside.dir : undefined,
		target: line.source.match(/^target (\S+)/)?.[1],
		entry: (Object.keys(entryLines) as Entry[]).find((entry) => line.source.startsWith(entryLines[entry])),
	};
});

function chunkByGroup<T extends { group?: string }>(items: T[]) {
	const chunks: { group?: string; items: { item: T; index: number }[] }[] = [];

	items.forEach((item, index) => {
		const last = chunks.at(-1);
		if (last && last.group === item.group) last.items.push({ item, index });
		else chunks.push({ group: item.group, items: [{ item, index }] });
	});

	return chunks;
}

interface Row {
	key: string;
	path: string;
	name: string;
	depth: number;
	folder: boolean;
	output?: Output;
}

interface Node {
	children: Map<string, Node>;
	output?: Output;
}

function treeRows(folder: Folder): Row[] {
	const written = folder.files.filter((output) => !output.missing);
	const root: Node = { children: new Map() };

	for (const output of folder.files) {
		const parent = output.path.slice(0, output.path.lastIndexOf("/") + 1);
		const nests = !output.missing || (parent !== "" && written.some((other) => other.path.startsWith(parent)));
		let node = root;

		for (const part of nests ? output.path.split("/") : [output.path]) {
			if (!node.children.has(part)) node.children.set(part, { children: new Map() });
			node = node.children.get(part)!;
		}
		node.output = output;
	}

	const rank = (node: Node) => (node.output?.missing ? 2 : node.children.size ? 0 : 1);
	const walk = (node: Node, prefix: string, depth: number): Row[] =>
		[...node.children]
			.sort(([a, first], [b, second]) => rank(first) - rank(second) || (a < b ? -1 : 1))
			.flatMap(([name, child]) => {
				const isFolder = child.children.size > 0 || name.endsWith("/");
				const path = `${prefix}${name}${child.children.size ? "/" : ""}`;
				const label = child.children.size ? `${name}/` : name;
				const row = { key: `${folder.target}:${path}`, path, name: label, depth, folder: isFolder, output: child.output };

				return [row, ...walk(child, path, depth + 1)];
			});

	return walk(root, "", 1);
}

const folders = step.folders.map((folder) => ({ ...folder, rows: treeRows(folder) }));
const projectRows = treeRows({ target: "project", files: (step.projectFiles ?? []).map((path) => ({ path })) });
const fencedLines = chunkByGroup(lines);
const fencedFolders = chunkByGroup(folders);

function icon(row: Row): Component {
	if (row.folder) return FolderIcon;
	if (row.name.endsWith(".pw.toml")) return FileDown;
	if (row.name.endsWith(".jar") || row.name.endsWith(".zip")) return FileArchive;
	if (row.name.endsWith(".png")) return FileImage;
	return FileText;
}

function nameParts(name: string): [string, string] {
	const jar = name.match(/^(.*?)([a-z]+)(-.*\.jar)$/i);
	return jar ? [jar[1] + jar[2], jar[3]] : [name, ""];
}

const pickedTarget = ref<string | undefined>();
const hoveredTarget = ref<string | undefined>();
const viewedTarget = computed(() =>
	step.selectable ? (hoveredTarget.value ?? pickedTarget.value) : step.viewedTarget,
);
const viewedFolder = computed(() => folders.find((folder) => folder.target === viewedTarget.value));

function previewTarget(event: PointerEvent, target?: string) {
	if (step.selectable && event.pointerType === "mouse") hoveredTarget.value = target;
}

function pickTarget(target?: string) {
	if (!step.selectable) return;
	pickedTarget.value = target;
	hoveredTarget.value = undefined;
}

function viewedTargetGets(line: (typeof lines)[number]): boolean {
	const folder = viewedFolder.value;
	if (!folder) return true;
	if (line.group && line.group !== folder.group) return false;
	if (line.target) return line.target === folder.target;
	if (line.entry) return folder.files.some((output) => !output.missing && output.from === line.entry);
	if (line.dir) return folder.files.some((output) => !output.missing && output.path.startsWith(line.dir!));
	return true;
}

const wires = computed<Wire[]>(() => {
	const drawn = viewedFolder.value ? [viewedFolder.value] : folders;

	return lines.flatMap((line, from): Wire[] => {
		if (step.error) {
			return line.source === "platform paper" ? [{ from, kind: "error", to: ["error"] }] : [];
		}
		if (line.entry) {
			const to = drawn.flatMap((folder) =>
				folder.rows.filter((row) => row.output?.from === line.entry && !row.output?.missing).map((row) => row.key),
			);
			return to.length && viewedTargetGets(line) ? [{ from, kind: line.entry, to }] : [];
		}
		if (line.target) {
			const folder = drawn.find((folder) => folder.target === line.target);
			return folder ? [{ from, kind: "target", to: [folder.target] }] : [];
		}
		if (step.drawDirWires && line.opensDir) {
			const to = drawn.flatMap((folder) => folder.rows.filter((row) => row.path === line.opensDir).map((row) => row.key));
			return [{ from, kind: "dir", to }];
		}
		return [];
	});
});

const stage = ref<HTMLElement>();
const paths = ref<WirePath[]>([]);
let observer: ResizeObserver | undefined;

async function drawWires() {
	await nextTick();
	if (stage.value) paths.value = routeWires(stage.value, wires.value);
}

onMounted(() => {
	observer = new ResizeObserver(drawWires);
	observer.observe(stage.value!);
	document.fonts.ready.then(drawWires);
});
onBeforeUnmount(() => observer?.disconnect());
watch(wires, drawWires);
</script>

<template>
	<figure class="pack">
		<div v-if="step.selectable" class="segments" role="group" aria-label="target">
			<button type="button" :aria-pressed="!pickedTarget" @click="pickTarget()">all</button>
			<button
				v-for="folder in folders"
				:key="folder.target"
				type="button"
				:aria-pressed="pickedTarget === folder.target"
				@click="pickTarget(folder.target)"
				@pointerenter="previewTarget($event, folder.target)"
				@pointerleave="previewTarget($event)"
			>
				{{ folder.target }}
			</button>
		</div>

		<div ref="stage" class="stage">
			<div class="source">
				<div class="card">
					<div class="title"><FileText :size="14" /> mcman.kdl</div>
					<div class="code shiki vp-code">
						<div
							v-for="chunk in fencedLines"
							:key="chunk.items[0].index"
							:class="{ fence: chunk.group, dim: viewedFolder && chunk.group && chunk.group !== viewedFolder.group }"
						>
							<span v-if="chunk.group" class="fence-name"><Fence :size="13" /> {{ chunk.group }}</span>
							<div
								v-for="{ item: line, index } in chunk.items"
								:key="index"
								class="line"
								:class="{
									new: line.isNew,
									blank: !line.source,
									dim: !viewedTargetGets(line),
									viewing: viewedTarget && line.target === viewedTarget,
									pickable: step.selectable && line.target,
								}"
								:data-line="index"
								:style="{ '--depth': line.depth }"
								@pointerenter="line.target && previewTarget($event, line.target)"
								@pointerleave="line.target && previewTarget($event)"
								@click="line.target && pickTarget(line.target)"
							>
								<i class="mark" :data-kind="line.entry ?? (line.target && 'target')">
									<component :is="shapes[line.entry]" v-if="line.entry" :size="11" fill="currentColor" />
									<FolderIcon v-else-if="line.target" :size="12" />
								</i>
								<span class="text" v-html="line.html" />
							</div>
						</div>
					</div>
				</div>

				<div v-if="projectRows.length" class="beside">
					<div class="title">next to mcman.kdl</div>
					<div v-for="row in projectRows" :key="row.key" class="row" :style="{ '--depth': row.depth - 1 }">
						<component :is="icon(row)" :size="15" class="icon" />
						<span class="name">{{ row.name }}</span>
					</div>
				</div>
			</div>

			<div class="outputs">
				<div v-if="step.error" class="error">
					<div class="title"><Terminal :size="14" /> mcman build</div>
					<div class="message" data-row="error">
						<span class="mark"><CircleX :size="16" /></span>
						<code>{{ step.error }}</code>
					</div>
				</div>

				<div
					v-for="chunk in fencedFolders"
					:key="chunk.items[0].index"
					:class="{ fence: chunk.group, dim: viewedFolder && chunk.group && chunk.group !== viewedFolder.group }"
				>
					<span v-if="chunk.group" class="fence-name"><Fence :size="13" /> {{ chunk.group }}</span>
					<div
						v-for="{ item: folder } in chunk.items"
						:key="folder.target"
						class="folder"
						:class="{ dim: viewedFolder && folder !== viewedFolder, viewing: folder === viewedFolder, pickable: step.selectable }"
						@pointerenter="previewTarget($event, folder.target)"
						@pointerleave="previewTarget($event)"
						@click="pickTarget(folder.target)"
					>
						<div class="row head" :data-row="folder.target">
							<span class="mark"><FolderIcon :size="15" fill="currentColor" /></span>
							<span class="name">{{ folder.target }}/</span>
							<span v-if="folder.side" class="tag">{{ folder.side }} side</span>
						</div>
						<div
							v-for="row in folder.rows"
							:key="row.key"
							class="row"
							:class="{ missing: row.output?.missing }"
							:data-row="row.key"
							:style="{ '--depth': row.depth }"
						>
							<span class="mark" :data-kind="row.output?.from">
								<component :is="shapes[row.output.from]" v-if="row.output?.from" :size="11" fill="currentColor" />
							</span>
							<component :is="icon(row)" :size="15" class="icon" />
							<span class="name">{{ nameParts(row.name)[0] }}<span class="version">{{ nameParts(row.name)[1] }}</span></span>
							<span v-if="row.output?.missing" class="tag">{{ row.output.missing }}</span>
						</div>
					</div>
				</div>
			</div>

			<svg class="wires" aria-hidden="true">
				<path v-for="path in paths" :key="path.key" :d="path.d" :data-kind="path.kind" />
			</svg>
		</div>
	</figure>
</template>

<style scoped>
.pack {
	--e-lithium: #0072b2;
	--e-modmenu: #d55e00;
	--e-graves: #009e73;
	--e-files: #c25a92;
	--e-luckperms: #b77f00;
	--fence: var(--vp-c-text-3);
	container-type: inline-size;
	margin: 32px 0 12px;
	font-size: 13px;
}

:global(.dark) .pack {
	--e-lithium: #5b9cf6;
	--e-modmenu: #e8710a;
	--e-graves: #1fc7a5;
	--e-files: #d65db1;
	--e-luckperms: #f5d94e;
}

[data-kind="lithium"] { color: var(--e-lithium); }
[data-kind="modmenu"] { color: var(--e-modmenu); }
[data-kind="graves"] { color: var(--e-graves); }
[data-kind="files"] { color: var(--e-files); }
[data-kind="luckperms"] { color: var(--e-luckperms); }
[data-kind="target"], [data-kind="dir"] { color: var(--vp-c-text-3); }
i[data-kind="target"] { color: var(--vp-c-text-2); }
[data-kind="error"] { color: var(--vp-c-danger-1); }

.stage {
	position: relative;
	display: flex;
	align-items: flex-start;
	gap: 84px;
}

.source {
	flex: 0 0 438px;
	min-width: 0;
}

.outputs {
	flex: 1;
	min-width: 0;
}

.card,
.beside {
	border-radius: 8px;
	background: var(--vp-code-block-bg);
}

.card {
	padding: 8px 10px 10px;
}

.title {
	display: flex;
	align-items: center;
	gap: 6px;
	margin-bottom: 6px;
	color: var(--vp-c-text-2);
	font-size: 12px;
}

.beside {
	margin-top: 8px;
	padding: 8px 12px;
}

.code {
	font-family: var(--vp-font-family-mono);
	font-size: 12.5px;
	line-height: 21px;
}

.line {
	display: flex;
	align-items: flex-start;
	border-radius: 4px;
}

.line.blank {
	height: 11px;
}

.line.new {
	border-radius: 0;
	background: var(--vp-code-line-highlight-color);
	box-shadow: inset 2px 0 var(--vp-c-brand-1);
}

.line .mark {
	flex: 0 0 18px;
	font-style: normal;
	margin-right: calc(var(--depth) * 2ch);
}

.line .text {
	min-width: 0;
	padding-left: 2ch;
	text-indent: -2ch;
	white-space: pre-wrap;
	overflow-wrap: anywhere;
}

.mark {
	display: inline-flex;
	flex: 0 0 16px;
	align-items: center;
	justify-content: center;
	height: 21px;
}

.fence {
	position: relative;
	margin: 12px 0 4px;
	padding: 8px 4px 4px;
	border: 2px dashed var(--fence);
	border-radius: 10px;
}

.card .fence {
	margin-inline: -4px;
	padding-inline: 2px;
}

.fence-name {
	position: absolute;
	top: -11px;
	right: 10px;
	display: inline-flex;
	align-items: center;
	gap: 4px;
	padding: 0 6px;
	border-radius: 4px;
	background: var(--vp-c-bg-alt);
	color: var(--vp-c-text-2);
	font: 600 12px/20px var(--vp-font-family-base);
}

.folder {
	padding: 4px 6px;
	border-radius: 8px;
}

.viewing {
	outline: 2px solid var(--vp-c-brand-1);
	outline-offset: -2px;
}

.folder + .folder {
	margin-top: 8px;
}

.row {
	display: flex;
	align-items: center;
	gap: 6px;
	min-height: 22px;
	padding-left: calc(var(--depth, 0) * 14px);
}

.row .icon {
	flex: none;
	color: var(--vp-c-text-2);
}

.row .name {
	min-width: 0;
	overflow-wrap: anywhere;
}

.head {
	font-weight: 600;
}

.head .mark {
	color: var(--vp-c-text-2);
}

.version {
	color: var(--vp-c-text-2);
}

.tag {
	flex: none;
	color: var(--vp-c-text-2);
	font-size: 11px;
	font-weight: 400;
}

.row.missing .mark {
	opacity: 0.6;
}

.row.missing .name,
.row.missing .icon {
	opacity: 0.55;
}

.row.missing .name {
	text-decoration: line-through;
}

.row.missing .tag {
	border: 1px dashed var(--vp-c-divider);
	border-radius: 4px;
	padding: 0 5px;
	white-space: nowrap;
}

.error {
	padding: 8px 12px 10px;
	border: 1px solid var(--vp-c-danger-1);
	border-radius: 8px;
}

.error .message {
	display: flex;
	gap: 8px;
	align-items: center;
}

.error .mark {
	color: var(--vp-c-danger-1);
}

.wires {
	position: absolute;
	inset: 0;
	width: 100%;
	height: 100%;
	overflow: visible;
	pointer-events: none;
}

.wires path {
	fill: none;
	stroke: currentColor;
	stroke-width: 1.5;
}

.wires path[data-kind="dir"] {
	stroke-dasharray: 5 3;
}

.dim {
	opacity: 0.25;
}

.dim .dim {
	opacity: 1;
}

.segments {
	position: sticky;
	top: 56px;
	z-index: 2;
	display: inline-flex;
	gap: 2px;
	margin-bottom: 12px;
	padding: 3px;
	border: 1px solid var(--vp-c-divider);
	border-radius: 10px;
	background: color-mix(in srgb, var(--vp-c-bg) 90%, transparent);
	backdrop-filter: blur(12px);
}

.segments button {
	padding: 4px 14px;
	border-radius: 8px;
	font-size: 13px;
	line-height: 22px;
}

.segments button[aria-pressed="true"] {
	background: var(--vp-c-brand-3);
	color: #fff;
}

.pickable {
	cursor: pointer;
}

.folder.pickable:hover {
	background: var(--vp-c-default-soft);
}

@container (max-width: 760px) {
	.stage {
		flex-direction: column;
		align-items: stretch;
		gap: 20px;
		padding-left: 40px;
	}

	.source {
		flex: none;
	}

	.code {
		font-size: 12px;
	}
}

@media (min-width: 960px) {
	.segments {
		top: calc(var(--vp-nav-height) + 8px);
	}
}

@media (max-width: 640px) {
	.segments {
		margin-left: 16px;
	}

	.pack {
		margin-inline: -16px;
	}
}
</style>
