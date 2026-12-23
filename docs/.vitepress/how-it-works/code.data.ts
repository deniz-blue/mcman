import { createMarkdownRenderer, defineLoader, type SiteConfig } from "vitepress";
import { pictures, type PictureName, type PictureRow } from "./pictures";

declare const data: Record<PictureName, string[]>;
export { data };

export default defineLoader({
	watch: ["./pictures.ts"],
	async load(): Promise<Record<string, string[]>> {
		const config = (globalThis as unknown as { VITEPRESS_CONFIG: SiteConfig }).VITEPRESS_CONFIG;
		const markdown = await createMarkdownRenderer(config.srcDir, config.markdown, config.site.base, config.logger);
		const highlight = (rows: PictureRow[]) => {
			const fence = "```kdl\n" + rows.map((row) => row.line?.text.trimStart() ?? "").join("\n") + "\n```";

			return markdown
				.render(fence)
				.split("<code>")[1]
				.split("</code>")[0]
				.split("\n")
				.map((line) => line.replace(/^<span class="line">/, "").replace(/<\/span>$/, ""));
		};

		return Object.fromEntries(Object.entries(pictures).map(([name, rows]) => [name, highlight(rows)]));
	},
});
