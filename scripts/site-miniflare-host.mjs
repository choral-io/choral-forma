import { readFile } from "node:fs/promises";

import { Miniflare } from "miniflare";

const [configuration, port] = process.argv.slice(2);
const config = JSON.parse(await readFile(configuration, "utf8"));
const host = new Miniflare({
    host: "127.0.0.1",
    port: Number(port),
    cf: false,
    enableDevRegistry: false,
    telemetry: { enabled: false },
    workers: [
        {
            config: {
                ...config,
                // Miniflare needs an entry module even when its asset router handles every request.
                manifest: {
                    mainModule: "assets-only.mjs",
                    modules: {
                        "assets-only.mjs": {
                            type: "esm",
                            contents: 'export default { fetch() { throw new Error("Asset-only routing bypassed"); } };',
                        },
                    },
                },
                assets: { ...config.assets, hasUserWorker: false },
            },
        },
    ],
});
console.log(String(await host.ready));
