import { readFile } from "node:fs/promises";
import { join } from "node:path";

// The default minimatch entry prebundles its dependencies, hiding them from
// esbuild's metafile. Resolve the unbundled entry from the original importer.
export const unbundledMinimatch = {
    name: "unbundled-minimatch",
    setup(build) {
        build.onResolve({ filter: /^minimatch$/ }, ({ kind, resolveDir }) =>
            build.resolve("minimatch/raw", { kind, resolveDir }),
        );
    },
};

export async function checkBundledNotices(metafiles, notices, workingDirectory) {
    // The icons and generated CSS enter the VSIX as assets, outside the JS module graph.
    const packageRoots = new Set([
        "node_modules/lucide-react",
        "../../packages/temporal-view/node_modules/tailwindcss",
        "../../packages/temporal-view/node_modules/daisyui",
    ]);
    for (const { outputs } of metafiles) {
        for (const { inputs } of Object.values(outputs)) {
            for (const [input, { bytesInOutput }] of Object.entries(inputs)) {
                if (bytesInOutput === 0) continue;
                // Select the innermost package in nested and pnpm node_modules layouts.
                const root = /^(?:.*\/)?node_modules\/(?:@[^/]+\/)?[^/]+(?=\/)/u.exec(input.replaceAll("\\", "/"));
                if (root) packageRoots.add(root[0]);
            }
        }
    }
    const missing = new Set();
    for (const root of packageRoots) {
        const { name, version } = JSON.parse(await readFile(join(workingDirectory, root, "package.json"), "utf8"));
        const identifier = `${name}@${version}`;
        if (!notices.includes(`\`${identifier}\``)) missing.add(identifier);
    }
    if (missing.size) {
        throw new Error(`Missing from THIRD_PARTY_NOTICES.md: ${[...missing].sort().join(", ")}`);
    }
}
