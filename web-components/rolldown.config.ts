import { readFile } from "node:fs/promises";
import { defineConfig, type Plugin } from "rolldown";

const STYLES = "./styles/processed.css";

/** Adds the styles, which PostCSS has made, and says under which names the server finds everything. */
const stylesAndManifest: Plugin = {
	name: "styles-and-manifest",
	async buildStart() {
		this.addWatchFile(STYLES);
		const source = await readFile(STYLES);
		this.emitFile({ type: "asset", name: "bundle.css", source });
	},
	generateBundle(_, bundle) {
		const names = Object.values(bundle).flatMap((file) => {
			if (file.type === "asset") {
				return file.names.map((name) => [name, file.fileName]);
			}
			return file.isEntry ? [[`${file.name}.js`, file.fileName]] : [];
		});
		const source = JSON.stringify(Object.fromEntries(names), null, 2);
		this.emitFile({ type: "asset", fileName: "manifest.json", source });
	},
};

export default defineConfig({
	input: {
		bundle: "./index.ts",
		datastar: "./datastar.ts",
	},
	output: {
		dir: "../static/dist",
		format: "esm",
		// The names change with the content, so a browser may keep a file for ever.
		entryFileNames: "[name].[hash].js",
		chunkFileNames: "[name].[hash].js",
		assetFileNames: "[name].[hash].[ext]",
		sourcemap: process.env.NODE_ENV !== "production",
	},
	// Lit's @customElement and @property need TypeScript's older decorators.
	// tsconfig.json says so too, and Rolldown would warn that it is said twice.
	transform: {
		decorator: {
			legacy: true,
		},
	},
	checks: {
		configurationFieldConflict: false,
	},
	plugins: [stylesAndManifest],
});
