import { build } from "esbuild";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { resolve, win32 } from "node:path";
import test from "node:test";
import { bundledManifestPaths, checkBundledNotices } from "./bundled-notices.mjs";

const root = resolve(import.meta.dirname, "..");

test("resolves relative inputs and preserves Windows drive and UNC roots", () => {
    const inputs = {
        "../../node_modules/semver/index.js": { bytesInOutput: 1 },
        "C:/repo/node_modules/minimatch/index.js": { bytesInOutput: 1 },
        "D:/repo/node_modules/.pnpm/@org+lib@1/node_modules/@org/lib/index.js": { bytesInOutput: 1 },
        "\\\\server\\share\\node_modules\\lib\\index.js": { bytesInOutput: 1 },
    };
    const metafile = { outputs: { "dist/extension.cjs": { inputs } } };
    const manifests = bundledManifestPaths([metafile], "C:\\Temp\\extensions\\vscode", win32);
    assert.ok(manifests.includes("C:\\Temp\\node_modules\\semver\\package.json"));
    assert.ok(manifests.includes("C:\\repo\\node_modules\\minimatch\\package.json"));
    assert.ok(manifests.includes("D:\\repo\\node_modules\\.pnpm\\@org+lib@1\\node_modules\\@org\\lib\\package.json"));
    assert.ok(manifests.includes("\\\\server\\share\\node_modules\\lib\\package.json"));
});

for (const absolute of [false, true]) {
    test(`checks notices for ${absolute ? "absolute" : "relative"} esbuild inputs`, async () => {
        const { metafile } = await build({
            absWorkingDir: root,
            absPaths: absolute ? ["metafile"] : [],
            entryPoints: ["vscode-languageclient/node"],
            platform: "node",
            metafile: true,
            write: false,
        });
        const notices = await readFile(resolve(root, "THIRD_PARTY_NOTICES.md"), "utf8");
        await checkBundledNotices([metafile], notices, root);
        await assert.rejects(
            checkBundledNotices([metafile], notices.replaceAll("`vscode-languageclient@", "`omitted@"), root),
            /Missing from THIRD_PARTY_NOTICES\.md: vscode-languageclient@/u,
        );
    });
}
