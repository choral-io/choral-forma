import { readFile } from "node:fs/promises";
import path from "node:path";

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

export function bundledManifestPaths(metafiles, workingDirectory, paths = path) {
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
    // esbuild keeps absolute input paths when a Windows junction crosses drives.
    return Array.from(packageRoots, (root) => paths.resolve(workingDirectory, root, "package.json"));
}

export async function checkBundledNotices(metafiles, notices, workingDirectory) {
    const missing = new Set();
    for (const manifest of bundledManifestPaths(metafiles, workingDirectory)) {
        const { name, version } = JSON.parse(await readFile(manifest, "utf8"));
        const identifier = `${name}@${version}`;
        if (!notices.includes(`\`${identifier}\``)) missing.add(identifier);
    }
    if (missing.size) {
        throw new Error(`Missing from THIRD_PARTY_NOTICES.md: ${[...missing].sort().join(", ")}`);
    }
}
