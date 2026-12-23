<script setup lang="ts">
import { Circle, FileArchive, FileText, Folder, Triangle } from "@lucide/vue";
import { nextTick, onBeforeUnmount, onMounted, ref, type Component } from "vue";
import { pictures, type Mark, type Picture, type PictureName } from "./pictures";
import { routeWires, type Wire, type WirePath } from "./wires";

const props = defineProps<{ picture: PictureName }>();
const { rows, fences = [] }: Picture = pictures[props.picture];

const shapes: Record<Mark, Component> = { circle: Circle, triangle: Triangle };

const wires: Wire[] = rows.flatMap(({ addon }, row) => {
	if (!addon) return [];
	const to = rows.flatMap(({ entry }, at) => (entry?.mark === addon.mark ? [at] : []));
	return [{ row, to, mark: addon.mark }];
});

const addonsAbove = fences.length > 0;
const layout = addonsAbove ? "fenced" : wires.length > 0 ? "beside" : "tree";

const rowTracks = rows
	.map((row) => (row.addon || row.entry ? "var(--row)" : "var(--between-groups)"))
	.join(" ");

function icon(name: string): Component {
	if (name.endsWith("/")) return Folder;
	if (name.endsWith(".jar")) return FileArchive;
	return FileText;
}

const figure = ref<HTMLElement>();
const paths = ref<WirePath[]>([]);
let observer: ResizeObserver | undefined;

async function drawWires() {
	await nextTick();
	if (figure.value) paths.value = routeWires(figure.value, wires, addonsAbove ? "right" : "left");
}

onMounted(() => {
	observer = new ResizeObserver(drawWires);
	observer.observe(figure.value!);
	document.fonts.ready.then(drawWires);
});
onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
	<figure ref="figure" class="picture" :class="layout" :style="{ gridTemplateRows: rowTracks }">
		<div class="entries-column" :style="{ gridRow: `1 / ${rows.length + 1}` }" />
		<div class="outer-column" :style="{ gridRow: `1 / ${rows.length + 1}` }" />
		<div
			v-for="fence in fences"
			:key="fence.color"
			class="fence"
			:data-fence="fence.color"
			:style="{ gridRow: `${fence.from + 1} / ${fence.to + 2}` }"
		/>

		<template v-for="(row, index) in rows" :key="index">
			<div
				v-if="row.addon"
				class="addon"
				:data-addon="index"
				:data-mark="row.addon.mark"
				:style="{ gridRow: index + 1 }"
			>
				<component :is="shapes[row.addon.mark]" :size="11" fill="currentColor" />
				<span>{{ row.addon.name }}</span>
			</div>

			<div
				v-if="row.entry"
				class="entry"
				:class="{ root: !row.entry.depth && row.entry.name.endsWith('/') }"
				:data-entry="index"
				:style="{ gridRow: index + 1, '--depth': row.entry.depth ?? 0 }"
			>
				<i class="mark" :data-mark="row.entry.mark">
					<component :is="shapes[row.entry.mark]" v-if="row.entry.mark" :size="11" fill="currentColor" />
				</i>
				<component :is="icon(row.entry.name)" :size="15" class="icon" />
				<span class="name">{{ row.entry.name }}</span>
			</div>
		</template>

		<svg class="wires" aria-hidden="true">
			<path v-for="path in paths" :key="path.key" :d="path.d" :data-mark="path.mark" />
		</svg>
	</figure>
</template>

<style scoped>
.picture {
	--circle: #009e73;
	--triangle: #d55e00;
	--red: #d1242f;
	--blue: #0969da;
	--row: 28px;
	--gutter: 0px;
	--outer: 0px;
	--indent: 18px;
	--between-groups: 18px;
	position: relative;
	display: grid;
	grid-template-columns: max-content var(--gutter) max-content var(--outer);
	width: fit-content;
	margin: 20px 0 24px;
	font-size: 14px;
	line-height: var(--row);
	white-space: nowrap;
}

:global(.dark .picture) {
	--circle: #1fc7a5;
	--triangle: #e8710a;
	--red: #f47067;
	--blue: #539bf5;
}

.picture.tree {
	margin-left: -18px;
}

.picture.beside {
	--gutter: 48px;
}

.picture.fenced {
	--outer: 36px;
	margin-left: 12px;
}

[data-mark="circle"] { color: var(--circle); }
[data-mark="triangle"] { color: var(--triangle); }

.entries-column {
	grid-column: 3;
}

.outer-column {
	grid-column: 4;
}

.fence {
	grid-column: 3;
	margin: -6px -12px;
	border: 2px dashed;
	border-radius: 10px;
}

.fence[data-fence="red"] {
	border-color: var(--red);
	background: color-mix(in srgb, var(--red) 9%, transparent);
}

.fence[data-fence="blue"] {
	border-color: var(--blue);
	background: color-mix(in srgb, var(--blue) 9%, transparent);
}

.addon {
	position: relative;
	grid-column: 1;
	display: flex;
	align-items: center;
	gap: 6px;
	box-sizing: border-box;
	padding-inline: 10px 12px;
	border: 1px solid currentColor;
	border-radius: 8px;
	font-family: var(--vp-font-family-mono);
	font-size: 0.93em;
}

.addon span {
	color: var(--vp-c-text-1);
}

.fenced .addon {
	grid-column: 3;
	justify-self: start;
	margin-left: -12px;
}

.entry {
	position: relative;
	grid-column: 3;
	display: flex;
	align-items: center;
	gap: 6px;
}

.mark {
	display: inline-flex;
	flex: 0 0 12px;
	align-items: center;
	justify-content: center;
	height: var(--row);
	margin-left: calc(var(--depth) * var(--indent));
	font-style: normal;
}

.icon {
	flex: none;
	color: var(--vp-c-text-2);
}

.root .icon {
	fill: currentColor;
}

.root .name {
	font-weight: 600;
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

@media (max-width: 640px) {
	.picture {
		--row: 26px;
		--indent: 12px;
		font-size: 13px;
	}

	.picture.beside {
		--gutter: 32px;
	}

	.picture.fenced {
		--outer: 24px;
		margin-left: 6px;
	}

	.fence,
	.fenced .addon {
		margin-inline-start: -6px;
	}

	.fence {
		margin-inline-end: -8px;
	}
}
</style>
