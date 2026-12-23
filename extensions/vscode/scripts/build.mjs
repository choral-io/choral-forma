import { build, context } from "esbuild";
import { readFile } from "node:fs/promises";
import { checkBundledNotices, unbundledMinimatch } from "./bundled-notices.mjs";

const production = process.argv.includes("--production");

const extensionOptions = {
    bundle: true,
    entryPoints: ["src/extension.ts"],
    external: ["vscode"],
    plugins: [unbundledMinimatch],
    format: "cjs",
    metafile: production,
    minify: production,
    outfile: "dist/extension.cjs",
    platform: "node",
    sourcemap: false,
    target: "node18",
};

const previewOptions = {
    loader: { ".css": "text" },
    define: { "process.env.NODE_ENV": '"production"' },
    bundle: true,
    entryPoints: ["src/preview-entry.ts"],
    format: "iife",
    metafile: production,
    minify: production,
    outfile: "dist/markdown-preview.js",
    platform: "browser",
    sourcemap: false,
    target: "es2022",
};

if (process.argv.includes("--watch")) {
    const contexts = await Promise.all([context(extensionOptions), context(previewOptions)]);
    await Promise.all(contexts.map(async (buildContext) => await buildContext.watch()));
} else {
    const results = await Promise.all([build(extensionOptions), build(previewOptions)]);
    if (production) {
        const notices = await readFile(new URL("../THIRD_PARTY_NOTICES.md", import.meta.url), "utf8");
        await checkBundledNotices(
            results.map(({ metafile }) => metafile),
            notices,
            process.cwd(),
        );
    }
}
