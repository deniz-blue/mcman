import type { Theme } from "vitepress";
import DefaultTheme from "vitepress/theme";
import OutputPicture from "../how-it-works/OutputPicture.vue";

export default {
	extends: DefaultTheme,
	enhanceApp: ({ app }) => {
		app.component("OutputPicture", OutputPicture);
	},
} satisfies Theme;
