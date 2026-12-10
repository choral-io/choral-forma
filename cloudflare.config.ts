import { defineConfig } from "cf/config";

export const siteAssetsDirectory = "./dist/site";

export default defineConfig({
    worker: {
        name: "choral-forma-site",
        compatibilityDate: "2026-07-28",
        workersDev: false,
        previewUrls: false,
        domains: ["forma.choral.io"],
        assets: {
            htmlHandling: "drop-trailing-slash",
            notFoundHandling: "404-page",
        },
    },
});
