import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";

import { checkFdeProfile } from "./check-fde-example-contracts.mjs";
import { checkStaticLinks } from "./check-static-links.mjs";
import { checkDiagnostics } from "./check-workspace-contracts.mjs";

test("FDE evidence preserves the negative result, documented command and project identity", () => {
    const output = "fixture=ack-window profile=production-naive cases=4 passed=2 failed=2";
    const customer = {
        commands: [
            "node engineering/fixture/scripts/run-regression.mjs --config engineering/fixture/config/production-naive.json --input engineering/fixture/fixtures/production-events.json",
        ],
        expected: [output],
        exitStatus: "1",
        result: "failed-by-design",
    };
    const practice = {
        projectKey: "P-051",
        projectRef: "projects/p-051",
        environment: "production-like",
        actual: [output],
        exitStatus: "1",
        result: "failed-by-design",
        status: "failed-by-design",
    };
    const check = (a, b) => checkFdeProfile("production-naive", a, b);
    check(customer, practice);
    for (const change of [
        { commands: [customer.commands[0].replace("production-naive.json", "missing.json")] },
        { expected: [output, "unexpected"] },
        { result: "passed" },
        { exitStatus: "0" },
    ])
        assert.throws(() => check({ ...customer, ...change }, practice), assert.AssertionError);
    for (const change of [
        { actual: [output.replace("passed=2 failed=2", "passed=4 failed=0")] },
        { projectRef: "projects/p-042" },
        { projectKey: "P-042" },
        { environment: "staging" },
        { status: "passed" },
        { result: "passed" },
        { exitStatus: "0" },
    ])
        assert.throws(() => check(customer, { ...practice, ...change }), assert.AssertionError);
});

test("static checks detect a stale heading even when the page exists", (t) => {
    const output = mkdtempSync(join(tmpdir(), "forma-link-check-"));
    t.after(() => rmSync(output, { recursive: true, force: true }));
    const manifest = {
        entries: [],
        views: [],
        routes: [
            { path: "/", outputPath: "index.html" },
            { path: "/product.md", outputPath: "product.html" },
        ],
        resources: [{ publicPath: "/preview/-/raw/data.json", outputPath: "data.json" }],
    };
    const check = () => checkStaticLinks(output, { config: { rootPath: "/preview" }, manifest });
    writeFileSync(join(output, "product.html"), '<h2 id="current-scope">Current scope</h2>');
    writeFileSync(join(output, "data.json"), "{}");
    const home = (link) =>
        writeFileSync(
            join(output, "index.html"),
            `<a href="${link}">Scope</a><a href="//example.test/external">Remote</a><a href="/preview/-/raw/data.json">JSON</a>`,
        );
    home("/preview/product.md?mode=read#current%2Dscope");
    check();
    home("/preview/product.md#scope");
    assert.throws(check, /Missing fragment/u);
    home("/preview/missing.md");
    assert.throws(check, /Missing page or resource/u);
    home("/product.md");
    assert.throws(check, /Missing page or resource/u);
    home("/preview/-/raw/missing.json");
    assert.throws(check, /Missing page or resource/u);
});

test("static table checks detect missing links and links to another valid row", (t) => {
    const output = mkdtempSync(join(tmpdir(), "forma-table-check-"));
    t.after(() => rmSync(output, { recursive: true, force: true }));
    const entries = ["one.md", "two.md"].map((path) => ({ path, routePath: "/" + path }));
    const view = { mode: "table", routePath: "/-/views/items", dataPath: "items.json" };
    const routes = entries.map(({ path, routePath }) => ({ path: routePath, outputPath: path + ".html" }));
    for (const route of routes) writeFileSync(join(output, route.outputPath), "<h1>Entry</h1>");
    routes.push({ path: view.routePath, outputPath: "table.html" });
    const manifest = { entries, routes, resources: [], views: [view] };
    mkdirSync(join(output, "data"));
    const projection = {
        columns: [
            { field: "name", link: { target: "entry" } },
            { field: "related", link: { target: "entry" } },
        ],
        items: [
            {
                path: "one.md",
                fields: {
                    name: { kind: "value", value: "One" },
                    related: { kind: "reference", reference: { path: "two.md", title: "Two" } },
                },
            },
        ],
    };
    writeFileSync(join(output, "data", view.dataPath), JSON.stringify({ projection }));
    const check = (name, related) => {
        writeFileSync(
            join(output, "table.html"),
            `<main><section aria-label="View projection"><table><tbody><tr><td>${name}</td><td>${related}</td></tr></tbody></table></section></main>`,
        );
        checkStaticLinks(output, { config: { rootPath: "/preview" }, manifest, dataPath: "data" });
    };
    const one = '<a href="/preview/one.md">One</a>';
    const two = '<a href="/preview/two.md">Two</a>';
    check(one, two);
    assert.throws(() => check("One", two), /one.md name links/u);
    assert.throws(() => check(one.replace("one.md", "two.md"), two), /one.md name links/u);
    assert.throws(() => check(one, two.replace("two.md", "one.md")), /one.md related links/u);
});

test("diagnostic baselines reject a substituted path, severity or missing reference with unchanged counts", () => {
    const issue = {
        code: "entryRef.unresolved",
        path: "exhibits/all-day/opening.md",
        severity: "error",
        actual: "exhibits/missing.md",
    };
    const check = (diagnostic) =>
        checkDiagnostics("temporal-views", "check", {
            status: "failed",
            summary: { errors: 1, warnings: 0 },
            diagnostics: [diagnostic],
        });
    check(issue);
    for (const change of [
        { code: "schema.type.invalid" },
        { path: "other.md" },
        { severity: "warning" },
        { actual: "another.md" },
    ])
        assert.throws(() => check({ ...issue, ...change }), assert.AssertionError);
});
