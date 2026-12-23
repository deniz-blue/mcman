export type Mark = "circle" | "triangle";

export interface AddonChip {
	name: string;
	mark: Mark;
}

export interface OutputEntry {
	name: string;
	depth?: number;
	mark?: Mark;
}

export interface PictureRow {
	addon?: AddonChip;
	entry?: OutputEntry;
}

export interface Fence {
	color: "red" | "blue";
	from: number;
	to: number;
}

export interface Picture {
	rows: PictureRow[];
	fences?: Fence[];
}

const create: AddonChip = { name: "create", mark: "circle" };
const createJar: OutputEntry = { name: "create.jar", depth: 2, mark: "circle" };

export const pictures = {
	addons: {
		rows: [
			{ addon: create, entry: { name: "create.jar", mark: "circle" } },
			{},
			{ addon: { name: "folder", mark: "triangle" }, entry: { name: "a.txt", mark: "triangle" } },
			{ entry: { name: "b.txt", mark: "triangle" } },
		],
	},
	server: {
		rows: [
			{ entry: { name: "output/server/" } },
			{ entry: { name: "mods/", depth: 1 } },
			{ entry: createJar },
		],
	},
	modpack: {
		rows: [
			{ entry: { name: "output/modpack/" } },
			{ entry: { name: "pack.toml", depth: 1 } },
			{ entry: { name: "index.toml", depth: 1 } },
			{ entry: { name: "mods/", depth: 1 } },
			{ entry: { name: "create.pw.toml", depth: 2, mark: "circle" } },
		],
	},
	groups: {
		rows: [
			{ addon: create },
			{},
			{ entry: { name: "output/red-server/" } },
			{ entry: { name: "mods/", depth: 1 } },
			{ entry: createJar },
			{ entry: { name: "farmers-delight.jar", depth: 2 } },
			{},
			{ entry: { name: "output/blue-server/" } },
			{ entry: { name: "mods/", depth: 1 } },
			{ entry: createJar },
			{ entry: { name: "create-aeronautics.jar", depth: 2 } },
		],
		fences: [
			{ color: "red", from: 2, to: 5 },
			{ color: "blue", from: 7, to: 10 },
		],
	},
} satisfies Record<string, Picture>;

export type PictureName = keyof typeof pictures;
