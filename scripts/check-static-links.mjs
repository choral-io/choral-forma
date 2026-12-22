import { JSDOM } from "jsdom";
import assert from "node:assert/strict";
import { readFileSync, statSync } from "node:fs";
import { resolve } from "node:path";

import { stringifyStaticFieldValue } from "../packages/webapp/src/data/static-field-value.ts";
import { artifactFile } from "./static-site-artifact.mjs";

function checkTableLinks(page, view, projection, routes) {
    const rows = page.querySelectorAll('main [aria-label="View projection"] table > tbody > tr');
    assert.equal(rows.length, projection.items.length, view.routePath);
    for (const [index, item] of projection.items.entries()) {
        const cells = rows[index].cells;
        assert.equal(cells.length, projection.columns.length, item.path);
        for (const [i, column] of projection.columns.entries()) {
            const value = item.fields[column.field];
            const expected = [];
            if (value?.kind === "reference" || value?.kind === "referenceList") {
                const refs = value.kind === "reference" ? [value.reference] : value.references;
                for (const ref of refs) expected.push([routes.get(ref.path), ref.title]);
            } else if (column.link?.target === "entry") {
                const label = stringifyStaticFieldValue(value?.value);
                if (label) expected.push([routes.get(item.path), label]);
            }
            const actual = Array.from(cells[i].querySelectorAll("a[href]"), (a) => [
                a.getAttribute("href"),
                a.textContent,
            ]);
            assert.deepEqual(actual, expected, `${view.routePath} ${item.path} ${column.field} links`);
        }
    }
}

// Parse the initial HTML without running scripts or contacting external hosts.
export function checkStaticLinks(output, { config, manifest, dataPath }) {
    const rootPath = config.rootPath === "/" ? "" : config.rootPath;
    const routes = new Map(manifest.entries.map((item) => [item.path, rootPath + item.routePath]));
    const tables = new Map(
        manifest.views.filter((view) => view.mode === "table").map((view) => [view.routePath, view]),
    );
    const pages = new Map();
    const resources = new Set();
    for (const { publicPath, outputPath } of manifest.resources) {
        assert(statSync(artifactFile(output, outputPath)).isFile(), publicPath);
        resources.add(publicPath);
    }
    for (const { path, outputPath } of manifest.routes) {
        const page = JSDOM.fragment(readFileSync(artifactFile(output, outputPath), "utf8"));
        const view = tables.get(path);
        if (view) {
            const data = JSON.parse(readFileSync(artifactFile(output, dataPath + "/" + view.dataPath), "utf8"));
            checkTableLinks(page, view, data.projection, routes);
            tables.delete(path);
        }
        const ids = new Set(Array.from(page.querySelectorAll("[id]"), (element) => element.id));
        const links = Array.from(
            page.querySelectorAll("a[href], img[src], script[src], link[rel=stylesheet][href]"),
            (element) => element.getAttribute("href") ?? element.getAttribute("src"),
        );
        pages.set(rootPath + path, { ids, links });
    }
    assert.equal(tables.size, 0, "Every table needs a static route");
    for (const [source, { links }] of pages) {
        for (const link of links) {
            if (/^(?:[a-z][\w+.-]*:|\/\/)/iu.test(link)) continue;
            const { pathname, hash } = new URL(link, "https://workspace.invalid" + source);
            const label = `${source} links to ${link}`;
            if (resources.has(pathname)) continue;
            if (pathname.startsWith(rootPath + "/-/assets/")) {
                assert(statSync(artifactFile(output, pathname.slice(rootPath.length + 1))).isFile(), label);
                continue;
            }
            const target = pages.get(pathname);
            assert(target, `Missing page or resource: ${label}`);
            if (hash) assert(target.ids.has(decodeURIComponent(hash.slice(1))), `Missing fragment: ${label}`);
        }
    }
    return pages;
}

export function checkValidationExport(workspace, output, { config, manifest, dataPath }, pages) {
    const prefix = config.rootPath;
    const directory = "samples/workspace/export";
    const source = directory + "/index.md";
    const original = directory + "/record.json";
    const target = "samples/reader/reference-target.md";
    const entry = (path) => {
        const item = manifest.entries.find((entry) => entry.path === path);
        assert(item, path);
        return JSON.parse(readFileSync(artifactFile(output, dataPath + "/" + item.dataPath), "utf8"));
    };
    const dir = pages.get(prefix + "/" + directory);
    assert(dir.ids.has("before-the-listing"));
    assert(dir.links.includes(prefix + "/" + source));
    assert(!pages.has(prefix + "/" + directory + "/.index.md"));
    const links = pages.get(prefix + "/" + source).links;
    assert(links.includes(prefix + "/" + target + "#fragment-destination"));
    assert(links.includes("//example.test/guide"));
    assert(links.includes(prefix + "/" + original + ".md#source-data"));
    assert(links.includes(prefix + "/-/raw/" + original));
    const resource = manifest.resources.find((item) => item.path === original);
    assert.equal(resource.mediaType, "application/json");
    assert.deepEqual(
        readFileSync(artifactFile(output, resource.outputPath)),
        readFileSync(resolve(workspace.path, original)),
    );
    // Static relations collapse repeated references to the same document in both directions.
    const outgoing = entry(source).outgoing;
    assert.equal(outgoing.filter((edge) => edge.targetPath === target).length, 1);
    assert.equal(entry(target).backlinks.filter((edge) => edge.sourcePath === source).length, 1);
    assert(outgoing.some((edge) => edge.targetPath === "//example.test/guide"));
}
