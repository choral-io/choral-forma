import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { cp, mkdir, mkdtemp, readdir, readFile, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import test from "node:test";
import { promisify } from "node:util";

const execute = promisify(execFile);
const manifest = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8"));

test("keeps the public Marketplace identity in Preview", () => {
    assert.equal(manifest.publisher, "choral-io");
    assert.equal(manifest.name, "forma");
    assert.equal(manifest.displayName, "Forma by Choral");
    assert.equal(manifest.preview, true);
});

test("packages the Forma Marketplace icon", async () => {
    assert.equal(manifest.icon, "media/icon.png");
    const icon = await readFile(new URL(`../${manifest.icon}`, import.meta.url));
    assert.deepEqual([...icon.subarray(0, 8)], [137, 80, 78, 71, 13, 10, 26, 10]);
    assert.equal(icon.readUInt32BE(16), 256);
    assert.equal(icon.readUInt32BE(20), 256);
});

test("checks third-party notices through the production build", async (t) => {
    const root = resolve(import.meta.dirname, "..");
    const scratch = await mkdtemp(join(tmpdir(), "forma-vscode-notices-"));
    t.after(() => rm(scratch, { recursive: true, force: true }));
    const cwd = join(scratch, "extensions", "vscode");
    await mkdir(cwd, { recursive: true });
    for (const path of ["scripts", "src", "package.json"]) {
        await cp(join(root, path), join(cwd, path), { recursive: true });
    }
    const linkType = process.platform === "win32" ? "junction" : "dir";
    await symlink(join(root, "node_modules"), join(cwd, "node_modules"), linkType);
    await symlink(resolve(root, "../../packages"), join(scratch, "packages"), linkType);

    // CI runs extension tests before generating the preview CSS. The build loads it as text.
    const config = JSON.parse(await readFile(join(root, "tsconfig.json"), "utf8"));
    config.compilerOptions.paths["@choral-forma/temporal-view/preview.css"] = [
        "../../packages/temporal-view/src/preview.css",
    ];
    await writeFile(join(cwd, "tsconfig.json"), JSON.stringify(config));

    const notices = await readFile(join(root, "THIRD_PARTY_NOTICES.md"), "utf8");
    async function buildWithNotices(contents) {
        await writeFile(join(cwd, "THIRD_PARTY_NOTICES.md"), contents);
        await execute(process.execPath, ["scripts/build.mjs", "--production"], { cwd });
    }

    assert.ok(notices.includes("https://blueoakcouncil.org/license/1.0.0"));
    await buildWithNotices(notices);
    for (const output of [manifest.main, ...manifest.contributes["markdown.previewScripts"]]) {
        assert.ok((await readFile(join(cwd, output))).length > 0, output);
    }

    for (const name of [
        "minimatch",
        "@isaacs/nonrecursive-glob-match",
        "brace-expansion",
        "balanced-match",
        "sigma",
        "lucide-react",
        "tailwindcss",
        "daisyui",
    ]) {
        await t.test(`rejects a missing ${name} notice`, async () => {
            const withoutPackage = notices.replaceAll(`\`${name}@`, "`omitted@");
            await assert.rejects(buildWithNotices(withoutPackage), {
                stderr: new RegExp(`Missing from THIRD_PARTY_NOTICES\\.md: ${RegExp.escape(name)}@`),
            });
        });
    }
});

test("enhances the native Markdown preview without adding a second editor title action", () => {
    assert.equal(manifest.contributes["markdown.markdownItPlugins"], true);
    assert.deepEqual(manifest.contributes["markdown.previewStyles"], ["./media/preview.css"]);
    assert.deepEqual(manifest.contributes["markdown.previewScripts"], ["./dist/markdown-preview.js"]);
    assert.equal(manifest.contributes.menus?.["editor/title"], undefined);
});

test("contributes one Forma tree inside the built-in Explorer", () => {
    assert.equal(manifest.contributes.viewsContainers, undefined);
    assert.deepEqual(manifest.contributes.views.explorer, [{ id: "forma.workspace", name: "Forma" }]);
    assert.equal(manifest.contributes.menus["view/title"][0].when, "view == forma.workspace");
});

test("vendors only the Lucide icons used by the Forma tree", async () => {
    const iconIds = JSON.parse(
        await readFile(new URL("../../../crates/forma-core/src/display-icon-registry.json", import.meta.url), "utf8"),
    );
    const iconFiles = iconIds.map((icon) => `${icon}.svg`).sort();
    for (const theme of ["light", "dark"]) {
        const files = await readdir(new URL(`../media/icons/lucide/${theme}/`, import.meta.url));
        assert.deepEqual(files.sort(), iconFiles);
    }
    assert.equal(manifest.dependencies?.["lucide-react"], undefined);
});

test("keeps the executable path in machine-level settings", () => {
    assert.equal(manifest.contributes.configuration.properties["forma.path"].scope, "machine");
});

test("contributes explicit managed CLI recovery commands", () => {
    const commands = manifest.contributes.commands.map(({ command }) => command);
    assert.ok(commands.includes("forma.installCli"));
    assert.ok(commands.includes("forma.selectCli"));
    assert.ok(commands.includes("forma.openCliInstructions"));
    assert.match(manifest.capabilities.untrustedWorkspaces.description, /does not download or execute/u);
});

test("keeps the main workspace configuration resource-scoped", () => {
    const setting = manifest.contributes.configuration.properties["forma.workspaceConfig"];
    assert.equal(setting.scope, "resource");
    assert.equal(setting.default, ".forma.md");
});

test("contributes a resource-scoped Frontmatter default state", () => {
    const setting = manifest.contributes.configuration.properties["forma.preview.frontmatterDefaultState"];
    assert.equal(setting.scope, "resource");
    assert.equal(setting.default, "collapsed");
    assert.deepEqual(setting.enum, ["collapsed", "expanded"]);
});
