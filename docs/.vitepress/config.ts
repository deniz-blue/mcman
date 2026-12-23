import { defineConfig, type DefaultTheme } from "vitepress";

const page = (text: string, link: string): DefaultTheme.SidebarItem => ({ text, link });

export default defineConfig({
	title: "mcman",
	description: "Documentation for mcman",
	appearance: "dark",

	markdown: {
		// Shiki ships no KDL grammar; HCL's is the closest.
		languageAlias: { kdl: "hcl" },
	},

	themeConfig: {
		search: { provider: "local" },

		nav: [
			{ text: "Guide", link: "/concepts/getting-started", activeMatch: "^/concepts/" },
			{ text: "Commands", link: "/commands/", activeMatch: "^/commands/" },
			{ text: "Reference", link: "/reference/manifest", activeMatch: "^/reference/" },
		],

		sidebar: [
			page("Installation", "/installation"),
			{
				text: "Guide",
				items: [
					page("Getting started", "/concepts/getting-started"),
					page("Targets", "/concepts/targets"),
					page("Lockfile and store", "/concepts/lockfile"),
				],
			},
			{
				text: "Commands",
				items: [
					page("Overview", "/commands/"),
					page("init", "/commands/init"),
					page("build and update", "/commands/build"),
					page("edit", "/commands/edit"),
					page("lsp", "/commands/lsp"),
					page("api", "/commands/api"),
				],
			},
			{
				text: "Modpacks",
				items: [
					page("Import", "/commands/import"),
					page("Export", "/commands/export"),
				],
			},
			{
				text: "Reference",
				items: [
					page("mcman.kdl", "/reference/manifest"),
					page("platform", "/reference/platforms"),
					page("use", "/reference/use"),
					page("package", "/reference/package"),
					page("Settings and keys", "/reference/config"),
				],
			},
		],

		outline: [2, 3],
		socialLinks: [{ icon: "github", link: "https://github.com/deniz-blue/mcman" }, { icon: "discord", link: "https://discord.gg/2sbSsjZBeH" }],
	},
});
