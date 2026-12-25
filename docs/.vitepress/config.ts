import kdl from "@shikijs/langs/kdl";
import { defineConfig, type DefaultTheme } from "vitepress";
import reference from "./reference-sidebar.json";

const page = (text: string, link: string): DefaultTheme.SidebarItem => ({ text, link });

export default defineConfig({
	title: "mcman",
	description: "Documentation for mcman",
	appearance: "dark",

	srcExclude: ["examples/**", "generated/**"],
	markdown: { languages: kdl },

	head: [["link", { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" }]],

	themeConfig: {
		logo: "/mcman.svg",
		search: { provider: "local" },

		nav: [
			{ text: "Guide", link: "/concepts/getting-started", activeMatch: "^/(concepts|guides)/" },
			{ text: "Commands", link: "/commands/", activeMatch: "^/commands/" },
			{ text: "Reference", link: "/reference/manifest", activeMatch: "^/reference/" },
		],

		sidebar: [
			page("Installation", "/installation"),
			{
				text: "Guide",
				items: [
					page("How it works", "/concepts/how-it-works"),
					page("Getting started", "/concepts/getting-started"),
					page("Server and pack from one file", "/concepts/targets"),
					page("CurseForge", "/guides/curseforge"),
				],
			},
			{
				text: "Modpacks",
				items: [
					page("Make a modpack", "/commands/export"),
					page("Start from an existing pack", "/commands/import"),
					page("Updates with unsup", "/guides/unsup"),
					page("Updates with packwiz", "/guides/packwiz"),
					page("Updates with packweave", "/guides/packweave"),
					page("Prism or MultiMC instance", "/guides/instance"),
					page("Play while editing", "/guides/play"),
				],
			},
			{
				text: "Commands",
				items: [
					page("Overview", "/commands/"),
					page("build and update", "/commands/build"),
					page("pull", "/commands/pull"),
					page("check", "/commands/check"),
					page("diff", "/commands/diff"),
					page("fmt", "/commands/fmt"),
					page("edit", "/commands/edit"),
					page("browse", "/commands/browse"),
					page("lsp", "/commands/lsp"),
					page("api", "/commands/api"),
				],
			},
			{
				text: "Reference",
				items: [...reference, page("Settings and keys", "/reference/config")],
			},
		],

		outline: [2, 3],
		socialLinks: [{ icon: "github", link: "https://github.com/deniz-blue/mcman" }, { icon: "discord", link: "https://discord.gg/2sbSsjZBeH" }],
	},
});
