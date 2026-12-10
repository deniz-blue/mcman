import deflist from "markdown-it-deflist";
import { defineConfig, type DefaultTheme } from "vitepress";

const page = (text: string, link: string): DefaultTheme.SidebarItem => ({ text, link });

const concepts = [
	page("Getting Started", "/concepts/getting-started"),
	page("Importing Modpacks", "/concepts/importing-modpacks"),
	page("Building", "/concepts/building"),
	page("Variables and Bootstrapping", "/concepts/variables"),
	page("Development Mode", "/concepts/dev"),
	page("Using Worlds", "/concepts/using-worlds"),
	page("Networks", "/concepts/network"),
	page("Caching", "/concepts/caching"),
	page("Options/Misc", "/concepts/options"),
];

const commands = [
	page("Overview", "/commands/"),
	page("init", "/commands/init"),
	page("build", "/commands/build"),
	page("run", "/commands/run"),
	page("dev", "/commands/dev"),
	page("cache", "/commands/cache"),
	page("world pack|unpack", "/commands/world"),
	page("Import", "/commands/import"),
	page("Export", "/commands/export"),
	page("info", "/commands/info"),
	page("pull", "/commands/pull"),
	page("markdown", "/commands/markdown"),
	page("env", "/commands/env"),
	page("version", "/commands/version"),
];

const serverTypes = [
	page("Overview", "/reference/servertype/"),
	page("Vanilla", "/reference/servertype/vanilla"),
	page("Fabric", "/reference/servertype/fabric"),
	page("Quilt", "/reference/servertype/quilt"),
	page("NeoForge", "/reference/servertype/neoforge"),
	page("Forge", "/reference/servertype/forge"),
	page("PaperMC", "/reference/servertype/papermc"),
	page("PurpurMC", "/reference/servertype/purpurmc"),
	page("BungeeCord", "/reference/servertype/bungeecord"),
	page("BuildTools", "/reference/servertype/buildtools"),
];

const downloadables = [
	page("Overview", "/reference/downloadable/"),
	page("Modrinth", "/reference/downloadable/modrinth"),
	page("CurseRinth", "/reference/downloadable/curserinth"),
	page("Hangar", "/reference/downloadable/hangar"),
	page("Spigot", "/reference/downloadable/spigot"),
	page("GitHub Releases", "/reference/downloadable/github-releases"),
	page("Jenkins", "/reference/downloadable/jenkins"),
	page("Maven", "/reference/downloadable/maven"),
	page("Custom URL", "/reference/downloadable/custom-url"),
];

const reference = [
	page("server.toml", "/reference/server.toml"),
	page("World", "/reference/world"),
	page("Markdown Options", "/reference/markdown-options"),
	page("Server Launcher", "/reference/server-launcher"),
	page("ClientSideMod", "/reference/clientsidemod"),
	page("network.toml", "/reference/network.toml"),
	page("Hook", "/reference/hook"),
	page("Lockfile", "/reference/lockfile"),
	{ text: "Server Types", collapsed: true, items: serverTypes },
	{ text: "Downloadable", collapsed: true, items: downloadables },
];

export default defineConfig({
	title: "mcman",
	description: "Documentation for mcman",
	appearance: "dark",
	markdown: {
		// Shiki ships no KDL grammar; HCL's is the closest.
		languageAlias: { kdl: "hcl" },
		config: (md) => {
			md.use(deflist);
		},
	},
	themeConfig: {
		search: { provider: "local" },
		nav: [
			{ text: "Concepts", link: "/concepts/getting-started", activeMatch: "^/concepts/" },
			{ text: "Commands", link: "/commands/", activeMatch: "^/commands/" },
			{ text: "Reference", link: "/reference/server.toml", activeMatch: "^/reference/" },
		],
		sidebar: [
			page("Installation", "/installation"),
			{ text: "Concepts", items: concepts },
			{ text: "Commands", items: commands },
			{ text: "Reference", items: reference },
			{ text: "Diagrams", items: [page("Diagrams", "/diagrams/")] },
		],
		outline: [2, 3],
		socialLinks: [{ icon: "github", link: "https://github.com/deniz-blue/mcman" }],
	},
});
