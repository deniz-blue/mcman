import { createMarkdownRenderer, defineLoader, type SiteConfig } from "vitepress";
import { steps } from "./steps";

export interface Line {
	html: string;
	source: string;
	depth: number;
	isNew: boolean;
}

declare const data: Line[][];
export { data };

export default defineLoader({
	watch: ["./steps.ts"],
	async load(): Promise<Line[][]> {
		const config = (globalThis as unknown as { VITEPRESS_CONFIG: SiteConfig }).VITEPRESS_CONFIG;
		const markdown = await createMarkdownRenderer(config.srcDir, config.markdown, config.site.base, config.logger);

		return steps.map((step) => {
			const lines = step.kdlDiff.split("\n").map((line) => {
				const isNew = line.startsWith("+");
				const indented = isNew ? line.slice(1) : line;
				const source = indented.trimStart();

				return { source, depth: indented.length - source.length, isNew };
			});
			const fence = "```kdl\n" + lines.map((line) => line.source).join("\n") + "\n```";
			const rendered = markdown.render(fence).split("<code>")[1].split("</code>")[0].split("\n");

			return lines.map((line, index) => ({
				...line,
				html: rendered[index].replace(/^<span class="line">/, "").replace(/<\/span>$/, ""),
			}));
		});
	},
});
