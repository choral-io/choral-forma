import { readZip } from "@vscode/vsce/out/zip.js";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdir, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname } from "node:path";

import { resolveVsixOutput } from "./package-output.mjs";

const manifest = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8"));
const output = resolveVsixOutput({
    manifest,
    override: process.env.VSIX_OUT,
    temporaryDirectory: tmpdir(),
});
await mkdir(dirname(output), { recursive: true });

const command = process.platform === "win32" ? "vsce.cmd" : "vsce";
const child = spawn(command, ["package", "--no-dependencies", "--out", output], {
    stdio: "inherit",
});
const [code] = await once(child, "close");
if (code !== 0) process.exit(code ?? 1);

const noticePath = "extension/third_party_notices.md";
const entries = await readZip(output, (path) => path === noticePath);
const notices = await readFile(new URL("../THIRD_PARTY_NOTICES.md", import.meta.url));
if (!entries.get(noticePath)?.equals(notices)) {
    throw new Error("Packaged THIRD_PARTY_NOTICES.md is missing or differs from the verified source.");
}
