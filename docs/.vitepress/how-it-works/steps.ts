export type Entry = "lithium" | "modmenu" | "graves" | "files" | "luckperms";

export interface Output {
	path: string;
	from?: Entry;
	missing?: "client only" | "server only" | "not copied";
}

export interface Folder {
	target: string;
	side?: "client" | "server";
	group?: string;
	files: Output[];
}

export interface Step {
	kdlDiff: string;
	projectFiles?: string[];
	folders: Folder[];
	error?: string;
	drawDirWires?: boolean;
	viewedTarget?: string;
	selectable?: boolean;
}

export const entryLines: Record<Entry, string> = {
	lithium: "use modrinth lithium",
	modmenu: "use modrinth modmenu",
	graves: 'use file "graves.zip"',
	files: 'use folder "files"',
	luckperms: "use modrinth luckperms",
};

const lithium: Output = { path: "mods/lithium-fabric-0.15.4+mc1.21.1.jar", from: "lithium" };
const lithiumMeta: Output = { path: "mods/lithium.pw.toml", from: "lithium" };
const modmenuMeta: Output = { path: "mods/modmenu.pw.toml", from: "modmenu" };
const luckperms: Output = { path: "plugins/LuckPerms-Bukkit-5.5.95.jar", from: "luckperms" };
const graves: Output = { path: "world/datapacks/graves.zip", from: "graves" };
const ownFiles: Output[] = [
	{ path: "server.properties", from: "files" },
	{ path: "server-icon.png", from: "files" },
];
const packIndex: Output[] = [{ path: "pack.toml" }, { path: "index.toml" }];

const missing = (why: Output["missing"], ...files: Output[]): Output[] =>
	files.map((file) => ({ ...file, missing: why }));

const sidedServer: Output[] = [
	lithium,
	...missing("client only", { path: "mods/modmenu-11.0.5.jar", from: "modmenu" }),
	graves,
	...ownFiles,
];
const sidedPack: Output[] = [...packIndex, lithiumMeta, modmenuMeta, graves, ...missing("server only", ...ownFiles)];

const grouped: Folder[] = [
	{ target: "server", side: "server", group: "fabric", files: sidedServer },
	{ target: "pack", side: "client", group: "fabric", files: sidedPack },
	{ target: "paper", side: "server", group: "paper", files: [luckperms, graves, ...ownFiles] },
];

const groupedKdlDiff = (mark: string) => `platform minecraft version="1.21.1"

use folder "files" meta:side=server
dir world {
	dir datapacks {
		use file "graves.zip"
	}
}

${mark}group fabric {
${mark}	platform fabric

	dir mods {
		use modrinth lithium
		use modrinth modmenu meta:side=client
	}

	target server path="server" type=server
	target pack path="pack" type=packwiz side=client
${mark}}

${mark}group paper {
${mark}	platform paper

${mark}	dir plugins {
${mark}		use modrinth luckperms
${mark}	}

${mark}	target paper path="paper" type=server
${mark}}`;

const groupedFiles = ["files/server.properties", "files/server-icon.png", "graves.zip"];

export const steps: Step[] = [
	{
		kdlDiff: `platform minecraft version="1.21.1"
platform fabric

+use modrinth lithium

+target server path="server"`,
		folders: [{ target: "server", files: [{ path: "lithium-fabric-0.15.4+mc1.21.1.jar", from: "lithium" }] }],
	},
	{
		kdlDiff: `platform minecraft version="1.21.1"
platform fabric

+dir mods {
	use modrinth lithium
+}

target server path="server"`,
		folders: [{ target: "server", files: [lithium] }],
		drawDirWires: true,
	},
	{
		kdlDiff: `platform minecraft version="1.21.1"
platform fabric

+dir world {
+	dir datapacks {
+		use file "graves.zip"
+	}
+}
dir mods {
	use modrinth lithium
}

target server path="server"`,
		projectFiles: ["graves.zip"],
		folders: [{ target: "server", files: [lithium, graves] }],
		drawDirWires: true,
	},
	{
		kdlDiff: `platform minecraft version="1.21.1"
platform fabric

+use folder "files"
dir world {
	dir datapacks {
		use file "graves.zip"
	}
}
dir mods {
	use modrinth lithium
}

target server path="server"`,
		projectFiles: groupedFiles,
		folders: [{ target: "server", files: [lithium, graves, ...ownFiles, { path: "files/", missing: "not copied" }] }],
	},
	{
		kdlDiff: `platform minecraft version="1.21.1"
platform fabric

use folder "files"
dir world {
	dir datapacks {
		use file "graves.zip"
	}
}
dir mods {
	use modrinth lithium
}

+target server path="server" type=server
+target pack path="pack" type=packwiz side=client`,
		projectFiles: groupedFiles,
		folders: [
			{ target: "server", files: [lithium, graves, ...ownFiles] },
			{ target: "pack", files: [...packIndex, lithiumMeta, graves, ...ownFiles] },
		],
	},
	{
		kdlDiff: `platform minecraft version="1.21.1"
platform fabric

+use folder "files" meta:side=server
dir world {
	dir datapacks {
		use file "graves.zip"
	}
}
dir mods {
	use modrinth lithium
+	use modrinth modmenu meta:side=client
}

target server path="server" type=server
target pack path="pack" type=packwiz side=client`,
		projectFiles: groupedFiles,
		folders: [
			{ target: "server", side: "server", files: sidedServer },
			{ target: "pack", side: "client", files: sidedPack },
		],
	},
	{
		kdlDiff: `platform minecraft version="1.21.1"
platform fabric
+platform paper

use folder "files" meta:side=server
dir world {
	dir datapacks {
		use file "graves.zip"
	}
}
dir mods {
	use modrinth lithium
	use modrinth modmenu meta:side=client
}

target server path="server" type=server
target pack path="pack" type=packwiz side=client
+target paper path="paper" type=server`,
		projectFiles: groupedFiles,
		folders: [],
		error: "a packwiz pack has no place for `paper`",
	},
	{ kdlDiff: groupedKdlDiff("+"), projectFiles: groupedFiles, folders: grouped },
	{ kdlDiff: groupedKdlDiff(""), projectFiles: groupedFiles, folders: grouped, viewedTarget: "paper" },
	{ kdlDiff: groupedKdlDiff(""), projectFiles: groupedFiles, folders: grouped, selectable: true },
];
