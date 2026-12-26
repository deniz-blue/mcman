import kdl from "@shikijs/langs/kdl";
import { defineConfig, type DefaultTheme } from "vitepress";
import { commands, manifest } from "./reference-sidebar.json";

const page = (text: string, link: string): DefaultTheme.SidebarItem => ({ text, link });

export default defineConfig({
	title: "mcman",
	description: "Documentation for mcman",
	appearance: "dark",

	srcExclude: ["examples/**", "old/**"],
	markdown: { languages: kdl },

	head: [["link", { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" }]],

	themeConfig: {
		logo: "/mcman.svg",
		search: { provider: "local" },

		nav: [
			{ text: "Guide", link: "/guide/installation", activeMatch: "^/guide/" },
			{ text: "Reference", link: "/reference/manifest", activeMatch: "^/reference/" },
		],

		sidebar: {
			"/guide/": [
				{
					text: "Guide",
					items: [
						page("Installation", "/guide/installation"),
						page("What mcman works with", "/guide/formats"),
						page("Your first project", "/guide/first-project"),
						page("Editing", "/guide/editing"),
						page("Addons", "/guide/addons"),
						page("Folders", "/guide/folders"),
						page("Targets", "/guide/targets"),
						page("Groups", "/guide/groups"),
					],
				},
				{
					text: "Going further",
					items: [
						page("Updating", "/guide/updating"),
						page("Including a modpack", "/guide/including"),
						page("Giving players updates", "/guide/sharing-a-pack"),
						page("CurseForge", "/guide/curseforge"),
						page("Building from source", "/guide/building-from-source"),
						page("Playing while editing", "/guide/play-while-editing"),
						page("Finding problems", "/guide/finding-problems"),
						page("Building on GitHub", "/guide/automation"),
						page("Coming from mcman 0.4", "/guide/from-0-4"),
					],
				},
			],
			"/reference/": [
				{ text: "Manifest", items: manifest },
				{ text: "Commands", items: commands },
				page("Settings and keys", "/reference/config"),
			],
		},

		outline: [2, 3],
		socialLinks: [{ icon: "github", link: "https://github.com/deniz-blue/mcman" }, { icon: "discord", link: "https://discord.gg/2sbSsjZBeH" }],
	},
});
