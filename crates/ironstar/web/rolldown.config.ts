import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { defineConfig, type Plugin } from "rolldown";

const STYLES = "./styles/processed.css";
/** The folder to which the addresses in look/faces.css are relative. */
const LOOK = "./styles/look/";
/** The icons that every page links. */
const ICONS = ["icon.svg", "favicon.ico", "apple-touch-icon.png"];

/** Emits the font files that a sheet names, under names that change with their content. */
async function withFonts(
	css: string,
	emit: (fileName: string, source: Uint8Array) => void,
): Promise<string> {
	const files = new Set(css.match(/fonts\/[\w-]+\.woff2/g));
	for (const file of files) {
		const source = await readFile(LOOK + file);
		const hash = createHash("sha256").update(source).digest("hex").slice(0, 8);
		const name = file.slice("fonts/".length).replace(".woff2", `.${hash}.woff2`);
		emit(name, source);
		css = css.replaceAll(file, name);
	}
	return css;
}

/** Adds the styles, which PostCSS has made, and the icons, and says under which names the server finds everything. */
const stylesAndManifest: Plugin = {
	name: "styles-and-manifest",
	async buildStart() {
		this.addWatchFile(STYLES);
		const source = await withFonts(await readFile(STYLES, "utf8"), (fileName, source) =>
			this.emitFile({ type: "asset", fileName, source }),
		);
		this.emitFile({ type: "asset", name: "bundle.css", source });
		for (const name of ICONS) {
			const source = await readFile(`./mark/${name}`);
			this.emitFile({ type: "asset", name, source });
		}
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
		dir: "dist",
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
