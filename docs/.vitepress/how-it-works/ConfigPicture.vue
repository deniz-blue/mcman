<script setup lang="ts">
import { Circle, Diamond, Fence, FileArchive, FileText, Folder, Square, Triangle } from "@lucide/vue";
import { nextTick, onBeforeUnmount, onMounted, ref, type Component } from "vue";
import { data as highlighted } from "./code.data";
import { pictures, type Mark, type PictureName, type PictureRow } from "./pictures";
import { routeWires, type Wire, type WirePath } from "./wires";

const props = defineProps<{ picture: PictureName }>();
const rows: PictureRow[] = pictures[props.picture];
const html = highlighted[props.picture];

const shapes: Record<Mark, Component> = {
	circle: Circle,
	triangle: Triangle,
	square: Square,
	diamond: Diamond,
};

const fences = rows.flatMap((row, from) => {
	if (!row.line?.text.startsWith("group ")) return [];
	const to = rows.findIndex((other, index) => index > from && other.line?.text === "}");
	return [{ from, to }];
});

const cardRows = rows.flatMap((row, index) =>
	row.line && !fences.some((fence) => index >= fence.from && index <= fence.to) ? [index] : [],
);
const card = { from: cardRows[0], to: cardRows.at(-1)! };

const rowTracks = rows
	.map((row) => (row.line || row.ownFile || row.written ? "minmax(var(--row), auto)" : "var(--between-groups)"))
	.join(" ");

function depth(text: string): number {
	return text.length - text.trimStart().length;
}

function icon(name: string): Component {
	if (name.endsWith("/")) return Folder;
	if (name.endsWith(".jar")) return FileArchive;
	return FileText;
}

function lineIcon(text: string): Component | undefined {
	const word = text.trimStart().split(" ")[0];
	if (word === "target") return Folder;
	if (word === "group") return Fence;
}

const wires: Wire[] = rows.flatMap((row, index): Wire[] => {
	const { line } = row;
	if (!line?.wireEntersFrom) return [];

	const folder = `${line.text.trim().split(" ")[1]}/`;
	const to = rows.flatMap(({ written }, at) => {
		if (!written || written.skipped) return [];
		return (line.mark ? written.mark === line.mark : written.name === folder) ? [at] : [];
	});

	return [{ row: index, to, entersFrom: line.wireEntersFrom, color: line.mark ?? line.text.split(" ")[0] }];
});

const picture = ref<HTMLElement>();
const paths = ref<WirePath[]>([]);
let observer: ResizeObserver | undefined;

async function drawWires() {
	await nextTick();
	if (picture.value) paths.value = routeWires(picture.value, wires);
}

onMounted(() => {
	observer = new ResizeObserver(drawWires);
	observer.observe(picture.value!);
	document.fonts.ready.then(drawWires);
});
onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
	<figure
		ref="picture"
		class="picture"
		:class="{ fenced: fences.length }"
		:style="{ gridTemplateRows: rowTracks }"
	>
		<div class="card" :style="{ gridRow: `${card.from + 1} / ${card.to + 2}` }" />
		<div class="files-column" :style="{ gridRow: `1 / ${rows.length + 1}` }" />
		<div class="outer-column" :style="{ gridRow: `1 / ${rows.length + 1}` }" />
		<div
			v-for="fence in fences"
			:key="fence.from"
			class="fence"
			:style="{ gridRow: `${fence.from + 1} / ${fence.to + 2}` }"
		/>

		<template v-for="(row, index) in rows" :key="index">
			<div
				v-if="row.line"
				class="line shiki vp-code"
				:data-line="index"
				:style="{ gridRow: index + 1, '--depth': depth(row.line.text) }"
			>
				<i class="mark" :data-color="row.line.mark ?? row.line.text.trim().split(' ')[0]">
					<component :is="shapes[row.line.mark]" v-if="row.line.mark" :size="11" fill="currentColor" />
					<component :is="lineIcon(row.line.text)" v-else-if="lineIcon(row.line.text)" :size="13" />
				</i>
				<span class="text" v-html="html[index]" />
			</div>

			<div
				v-if="row.ownFile"
				class="file own"
				:style="{ gridRow: index + 1, '--depth': row.ownFile.depth ?? 0 }"
			>
				<component :is="icon(row.ownFile.name)" :size="15" class="icon" />
				<span class="name">{{ row.ownFile.name }}</span>
			</div>

			<div
				v-if="row.written"
				class="file written"
				:class="{ skipped: row.written.skipped, top: !row.written.depth }"
				:data-file="index"
				:style="{ gridRow: index + 1, '--depth': row.written.depth ?? 0 }"
			>
				<i class="mark" :data-color="row.written.mark">
					<component :is="shapes[row.written.mark]" v-if="row.written.mark" :size="11" fill="currentColor" />
				</i>
				<component
					:is="icon(row.written.name)"
					:size="15"
					class="icon"
					:fill="row.written.depth ? 'none' : 'currentColor'"
				/>
				<span class="name">{{ row.written.name }}</span>
			</div>
		</template>

		<svg class="wires" aria-hidden="true">
			<path v-for="path in paths" :key="path.key" :d="path.d" :data-color="path.color" />
		</svg>
	</figure>
</template>

<style scoped>
.picture {
	--circle: #0072b2;
	--triangle: #d55e00;
	--square: #009e73;
	--diamond: #c25a92;
	--row: 28px;
	--gutter: 56px;
	--outer: 0px;
	--indent: 16px;
	--mark: 18px;
	--between-groups: 16px;
	position: relative;
	display: grid;
	grid-template-columns: max-content var(--gutter) max-content var(--outer);
	align-items: start;
	width: fit-content;
	margin: 36px 0 16px;
	font-size: 14px;
	line-height: var(--row);
}

.picture.fenced {
	--gutter: 96px;
	--outer: 40px;
	--between-groups: 22px;
	margin-left: 7px;
}

.picture.fenced .card {
	margin-inline: -7px;
}

:global(.dark) .picture {
	--circle: #5b9cf6;
	--triangle: #e8710a;
	--square: #1fc7a5;
	--diamond: #d65db1;
}

[data-color="circle"] { color: var(--circle); }
[data-color="triangle"] { color: var(--triangle); }
[data-color="square"] { color: var(--square); }
[data-color="diamond"] { color: var(--diamond); }
[data-color="target"], [data-color="dir"] { color: var(--vp-c-text-3); }
[data-color="group"] { color: var(--vp-c-text-2); }

.card {
	grid-column: 1;
	align-self: stretch;
	margin-block: -6px;
	border-radius: 8px;
	background: var(--vp-code-block-bg);
}

.files-column {
	grid-column: 3;
	align-self: stretch;
}

.outer-column {
	grid-column: 4;
	align-self: stretch;
}

.fence {
	grid-column: 1 / 4;
	align-self: stretch;
	margin: -3px -7px;
	border: 2px dashed var(--vp-c-text-3);
	border-radius: 10px;
	background: var(--vp-c-default-soft);
}

.line {
	position: relative;
	grid-column: 1;
	display: flex;
	align-items: flex-start;
	padding-inline: 8px 10px;
	font-family: var(--vp-font-family-mono);
	font-size: 0.93em;
}

.line .mark {
	margin-right: calc(var(--depth) * 2ch);
}

.line .text {
	white-space: pre;
}

.mark {
	display: inline-flex;
	flex: 0 0 var(--mark);
	align-items: center;
	justify-content: center;
	height: var(--row);
	font-style: normal;
}

.file {
	position: relative;
	display: flex;
	align-items: center;
	gap: 6px;
	height: var(--row);
	white-space: nowrap;
}

.written {
	grid-column: 3;
}

.written .mark {
	margin-right: -6px;
	margin-left: calc(var(--depth) * var(--indent));
}

.own {
	grid-column: 1;
	padding-left: calc(8px + var(--depth) * var(--indent));
}

.icon {
	flex: none;
	color: var(--vp-c-text-2);
}

.top .name {
	font-weight: 600;
}

.skipped {
	opacity: 0.5;
}

.skipped .name {
	text-decoration: line-through;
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

.wires path[data-color="dir"] {
	stroke-dasharray: 5 3;
}

@media (max-width: 640px) {
	.picture {
		--gutter: 16px;
		--row: 26px;
		--indent: 10px;
		--mark: 14px;
		margin-inline: -12px;
		font-size: clamp(11px, 3.4vw, 13px);
	}

	.picture.fenced {
		--gutter: 44px;
		--outer: 28px;
		margin-inline: -1px 0;
	}

	.line {
		padding-inline: 4px 6px;
	}

	.own {
		padding-left: calc(4px + var(--depth) * var(--indent));
	}

	.file {
		gap: 4px;
	}

	.written .mark {
		margin-right: -4px;
	}

	.icon {
		width: 1.1em;
		height: 1.1em;
	}
}
</style>
