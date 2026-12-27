import kdl from "@shikijs/langs/kdl";
import { defineConfig, type DefaultTheme } from "vitepress";
import { withSidebar } from "vitepress-sidebar";
import { commands, manifest } from "./reference-sidebar.json";

const page = (text: string, link: string): DefaultTheme.SidebarItem => ({ text, link });

const guideSections = ["introduction", "going-further", "misc"];

const config = withSidebar(defineConfig({
	title: "mcman",
	description: "Documentation for mcman",
	appearance: "dark",

	markdown: { languages: kdl },

	head: [["link", { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" }]],

	themeConfig: {
		logo: "/mcman.svg",
		search: { provider: "local" },

		nav: [
			{ text: "Guide", link: "/guide/introduction/0-what-is-mcman", activeMatch: "^/guide/" },
			{ text: "Reference", link: "/reference/manifest", activeMatch: "^/reference/" },
		],

		outline: [2, 3],
		socialLinks: [{ icon: "github", link: "https://github.com/deniz-blue/mcman" }, { icon: "discord", link: "https://discord.gg/2sbSsjZBeH" }],
	},
}), {
	scanStartPath: "guide",
	useTitleFromFileHeading: true,
	hyphenToSpace: true,
	capitalizeFirst: true,
	sortMenusByCustomFunction: (a, b) =>
		guideSections.indexOf(a.fileName) - guideSections.indexOf(b.fileName) ||
		a.fileName.localeCompare(b.fileName, undefined, { numeric: true }),
	prefixSeparator: /^\d+-/,
	removePrefixAfterOrdering: true,
});

config.themeConfig.sidebar = {
	"/guide/": { base: "/guide/", items: config.themeConfig.sidebar },
	"/reference/": [
		{ text: "Manifest", items: manifest },
		{ text: "Commands", items: commands },
		page("Settings and keys", "/reference/config"),
	],
};

export default config;
