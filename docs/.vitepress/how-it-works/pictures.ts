export type Mark = "circle" | "triangle" | "square" | "diamond";

export interface ConfigLine {
	text: string;
	mark?: Mark;
	wireEntersFrom?: "left" | "right";
}

export interface PictureFile {
	name: string;
	depth?: number;
	mark?: Mark;
	skipped?: boolean;
}

export interface PictureRow {
	line?: ConfigLine;
	ownFile?: PictureFile;
	written?: PictureFile;
}

const sodium: PictureFile = { name: "sodium.jar", depth: 1, mark: "circle" };

export const pictures = {
	target: [{ line: { text: "target server", wireEntersFrom: "left" }, written: { name: "server/" } }],
	use: [
		{ line: { text: "target server" }, written: { name: "server/" } },
		{ line: { text: "use modrinth sodium", mark: "circle", wireEntersFrom: "left" }, written: sodium },
	],
	dir: [
		{ line: { text: "target server" }, written: { name: "server/" } },
		{ line: { text: "dir mods {", wireEntersFrom: "left" }, written: { name: "mods/", depth: 1 } },
		{ line: { text: "\tuse modrinth sodium", mark: "circle" }, written: { ...sodium, depth: 2 } },
		{ line: { text: "}" } },
	],
	file: [
		{ line: { text: "target server" }, written: { name: "server/" } },
		{
			line: { text: 'use file "a.txt"', mark: "triangle", wireEntersFrom: "left" },
			written: { name: "a.txt", depth: 1, mark: "triangle" },
		},
	],
	folder: [
		{ line: { text: "target server" }, written: { name: "server/" } },
		{
			line: { text: 'use folder "stuff"', mark: "diamond", wireEntersFrom: "left" },
			written: { name: "a.txt", depth: 1, mark: "diamond" },
		},
		{ written: { name: "b.txt", depth: 1, mark: "diamond" } },
		{ ownFile: { name: "stuff/" }, written: { name: "stuff/", depth: 1, skipped: true } },
		{ ownFile: { name: "a.txt", depth: 1 } },
		{ ownFile: { name: "b.txt", depth: 1 } },
	],
	targets: [
		{ line: { text: "use modrinth sodium", mark: "circle", wireEntersFrom: "left" } },
		{ line: { text: "target server" }, written: { name: "server/" } },
		{ written: sodium },
		{ line: { text: "target pack" }, written: { name: "pack/" } },
		{ written: sodium },
	],
	side: [
		{ line: { text: "use modrinth sodium meta:side=client", mark: "circle", wireEntersFrom: "left" } },
		{ line: { text: "target server" }, written: { name: "server/" } },
		{ written: { ...sodium, skipped: true } },
		{ line: { text: "target pack" }, written: { name: "pack/" } },
		{ written: sodium },
	],
	group: [
		{ line: { text: "use a", mark: "circle", wireEntersFrom: "right" } },
		{},
		{ line: { text: "group one {" } },
		{ line: { text: "\ttarget x" }, written: { name: "x/" } },
		{ written: { name: "a", depth: 1, mark: "circle" } },
		{
			line: { text: "\tuse b", mark: "triangle", wireEntersFrom: "left" },
			written: { name: "b", depth: 1, mark: "triangle" },
		},
		{ line: { text: "}" } },
		{},
		{ line: { text: "group two {" } },
		{ line: { text: "\ttarget y" }, written: { name: "y/" } },
		{ written: { name: "a", depth: 1, mark: "circle" } },
		{
			line: { text: "\tuse c", mark: "square", wireEntersFrom: "left" },
			written: { name: "c", depth: 1, mark: "square" },
		},
		{ line: { text: "}" } },
	],
} satisfies Record<string, PictureRow[]>;

export type PictureName = keyof typeof pictures;
