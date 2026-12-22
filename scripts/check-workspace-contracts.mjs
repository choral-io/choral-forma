import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

import { checkFdeResultRows } from "./check-fde-example-contracts.mjs";

const validation = "forma-validation";
const temporal = "temporal-views";
const starter = "getting-started-workspace";
const product = "software-product-rd-workspace";
const practice = "fde-team-practice-workspace";
const customer = "fde-customer-project-workspace";

const workspaceCounts = new Map([
    [starter, { views: 8, create: 4 }],
    [product, { views: 6, create: 12 }],
    [customer, { views: 6, create: 12 }],
    [practice, { views: 5, create: 14 }],
    ["minimal-workspace", { views: 1, create: 1 }],
    [validation, { views: 6, create: 2 }],
    [temporal, { views: 2, create: 0 }],
]);

// These eleven Markdown samples deliberately exercise standalone, unmodified source.
const standalone = [
    "callouts",
    "callout-review",
    "disclosures",
    "reader",
    "edge-cases",
    "reading-p1",
    "review-regressions",
    "images",
    "viewers",
    "mermaid",
    "mermaid-geometry",
];
const opening = "exhibits/all-day/opening.md";
const invalid = "exhibits/all-day/invalid.md";
const missing = ["entryRef.unresolved", opening];
const intervalWarnings = [
    ["view.calendarIntervalInvalid", invalid],
    ["view.ganttIntervalInvalid", invalid],
    ["view.ganttDependencySelf", opening],
];

function expectedDiagnostics(name, operation) {
    if (name === validation && operation === "health") {
        return standalone.map((id) => ["workspaceHealth.noOutgoingReferences", `samples/markdown/${id}.md`]);
    }
    if (name !== temporal) return [];
    if (operation === "health") {
        const timed = ["exhibits/timed/evening.md", "exhibits/timed/point.md"];
        return [
            ["workspaceHealth.brokenReference", opening],
            ...timed.map((path) => ["workspaceHealth.noBacklinks", path]),
            ...[
                ...timed,
                invalid,
                ...["hidden", "installation", "unscheduled"].map((id) => `exhibits/all-day/${id}.md`),
            ].map((path) => ["workspaceHealth.noOutgoingReferences", path]),
        ];
    }
    return operation === "views" || operation === "site" ? [missing, ...intervalWarnings] : [missing];
}

export function checkDiagnostics(name, operation, result) {
    const expected = expectedDiagnostics(name, operation);
    const errors = name === temporal && operation !== "health" && operation !== "site" ? 1 : 0;
    const warnings = expected.length - errors;
    assert.equal(result.status, errors ? "failed" : warnings ? "warning" : "passed");
    const actual = result.diagnostics ?? [];
    assert.deepEqual(
        actual.map(({ code, path, severity }) => [code, path, severity]).sort(),
        expected.map(([code, path]) => [code, path, errors && code === missing[0] ? "error" : "warning"]).sort(),
    );
    if (operation === "site") {
        assert.equal(result.operation, "site.build");
        assert.equal(result.counts.warnings, warnings);
        for (const diagnostic of actual) assert.equal(diagnostic.routePath, "/" + diagnostic.path);
    } else {
        assert.equal(result.summary.errors, errors);
        assert.equal(result.summary.warnings, warnings);
    }
    if (name === temporal && operation !== "health") {
        assert.equal(actual.find((d) => d.code === missing[0]).actual, "exhibits/missing.md");
    }
}

export function checkPreviews(workspace, summary, read) {
    const { name, path } = workspace;
    const inputs = {
        customerKey: name === practice ? "C-024" : "C-017",
        customerRef: "customers/c-024",
        projectRef: "projects/p-051",
        projectKey: "P-051",
        sourceId: "SRC-785",
        skillId: "review-synthetic-delivery",
        summary: "Review local records before approval.",
    };
    const preview = (group, values, exit = 0) =>
        read(
            path,
            [
                "create",
                group,
                "--preview",
                "--json",
                ...Object.entries(values).flatMap(([key, value]) => ["--input", `${key}=${value}`]),
            ],
            `${name} preview ${group}`,
            exit,
        );
    const groups = summary.contentGroups.filter((group) => group.create);
    const expected = workspaceCounts.get(name);
    if (expected) assert.equal(groups.length, expected.create, `${name} create groups`);
    let count = 0;
    for (const { id, create } of groups) {
        assert.equal(
            Object.hasOwn(create, "templateMode"),
            false,
            `${name}/${id} requires the current Markdown template renderer. Run cargo build --locked --bin forma and pass --forma-bin target/debug/forma.`,
        );
        const titleField = create.inputs.some((input) => input.name === "name") ? "name" : "title";
        const required = create.inputs.filter((input) => input.required && input.name !== titleField);
        const values = {};
        for (const input of required) {
            assert.ok(inputs[input.name], `Missing sample value for ${id}.${input.name}`);
            values[input.name] = inputs[input.name];
        }
        for (const title of ["Review draft", "更新说明", 'Review "draft"', "Review\nsecond line"]) {
            const supplied = { [titleField]: title, ...values };
            const result = preview(id, supplied);
            assert.equal(result?.status, "passed", `${id} ${title}`);
            assert.equal(result.target.writable, true);
            assert.equal(result.target.conflict, false);
            assert.equal(result.target.template, create.template);
            assert.equal(existsSync(resolve(path, result.target.path)), false);
            const fields = result.content.frontmatter;
            for (const [key, value] of Object.entries(supplied)) {
                assert.equal(key === "skillId" ? fields.skill.id : fields[key], value, `${id}.${key}`);
                if (key.endsWith("Ref")) assert.ok(existsSync(resolve(path, value + ".md")), value);
            }
            if (name === validation && id === "cases") assert.deepEqual(fields.sampleRefs, []);
            if (name === product && id === "releases") assert.ok(!("date" in fields));
            if (name === starter && id === "tasks") {
                assert.deepEqual(fields.owners, []);
                assert.ok(!("dueDate" in fields));
            }
            count++;
        }
        for (const { name: key } of required) {
            const partial = { [titleField]: "Incomplete record", ...values };
            delete partial[key];
            const rejected = preview(id, partial, 1);
            assert.equal(rejected.diagnostics[0].code, "operation.inputInvalid", `${id}.${key}`);
        }
    }
    if (name === validation) {
        const inspected = read(
            path,
            ["inspect", "samples/workspace/export/index.md", "--json"],
            "fixture link sources",
        );
        const refs = inspected.entry.refs.filter((ref) => ref.targetPath === "samples/reader/reference-target.md");
        assert.deepEqual(refs.map((ref) => ref.source).sort(), ["body", "frontmatter"]);
        assert.equal(refs.find((ref) => ref.source === "body").fragment, "fragment-destination");
        const file = resolve(path, "cases/create-preview-and-conflicts.md");
        const before = readFileSync(file);
        const conflict = preview("cases", { title: "Create Preview and Conflicts" });
        assert.equal(conflict.status, "warning");
        assert.equal(conflict.target.path, "cases/create-preview-and-conflicts.md");
        assert.ok(conflict.target.conflict && !conflict.target.writable);
        assert.equal(conflict.diagnostics[0].code, "create.pathConflict");
        assert.deepEqual(readFileSync(file), before);
    }
    if (name === starter) {
        const rejected = preview("tasks", { title: "Invalid list", owners: "members/mira-chen" }, 1);
        assert.equal(rejected.diagnostics[0].code, "schema.type.invalid");
    }
    if (name === product) {
        assert.equal(
            preview("releases", { title: "Pilot", date: "soon" }, 1).diagnostics[0].code,
            "schema.format.invalid",
        );
        assert.equal(
            preview("releases", { title: "Pilot", date: "2026-08-12" }).content.frontmatter.date,
            "2026-08-12",
        );
    }
    console.log(`${name}-create-previews=${count}`);
}

export function checkViews(name, summary, result) {
    checkDiagnostics(name, "views", result);
    assert.equal(result.viewCount, summary.overview.views);
    const expected = workspaceCounts.get(name);
    if (expected) assert.equal(result.viewCount, expected.views, `${name} views`);
    const views = new Map(result.views.map(({ view, render }) => [view.id, render]));
    assert.equal(views.size, result.viewCount);
    for (const { id, mode } of summary.views) {
        const projection = views.get(id);
        assert.equal(projection?.kind, mode, id);
        if (mode === "graph") assert.ok(projection.nodes.length && projection.edges.length, id);
        if (mode === "table" || mode === "list") assert.ok(projection.items.length, id);
        if (mode === "kanban")
            assert.ok(
                projection.columns.some((column) => column.items.length),
                id,
            );
    }
    const get = (id) => views.get(".forma/views/" + id);
    const scheduled = (id, scheduled, unscheduled) =>
        assert.deepEqual(get(id).counts, {
            candidates: scheduled + unscheduled,
            scheduled,
            unscheduled,
            invalid: 0,
        });
    if (name === starter) {
        scheduled("calendar", 6, 1);
        scheduled("gantt", 6, 1);
        assert.equal(get("calendar").unscheduled[0].path, "tasks/validate-editor-link-navigation.md");
    } else if (name === product) {
        scheduled("delivery-timeline", 5, 1);
        scheduled("release-calendar", 1, 0);
        assert.equal(get("release-calendar").events[0].firstDate, "2026-07-15");
        assert.deepEqual(
            get("delivery-timeline")
                .edges.map(({ from, to, status }) => [from, to, status])
                .sort(),
            [
                ["tasks/document-product-scope.md", "tasks/unblock-release-copy-review.md", "anchored"],
                ["tasks/prepare-release-readiness-report.md", "tasks/review-release-scope.md", "anchored"],
            ],
        );
    } else if (name === customer) {
        assert.deepEqual(
            get("delivery-board").columns.map(({ id, items }) => [id, items.length]),
            [
                ["draft", 0],
                ["doing", 0],
                ["blocked", 0],
                ["reviewing", 1],
                ["done", 3],
            ],
        );
        checkFdeResultRows(get("profile-results").items, "verification");
        assert.ok(get("investigation-graph").edges.some((edge) => edge.field === "sources"));
    } else if (name === practice) {
        const observations = get("project-observation").items;
        assert.equal(observations.length, 1);
        assert.equal(observations[0].fields["fields.lastHealthStatus"].value, "passed");
        checkFdeResultRows(get("result-comparison").items, "practice");
        assert.equal(get("practice-graph").edges.filter((edge) => edge.field === "sourceProjects").length, 2);
    } else if (name === validation) {
        assert.equal(get("case-matrix").items.length, 11);
        scheduled("temporal-calendar", 3, 1);
        scheduled("temporal-gantt", 3, 1);
    } else if (name === temporal) {
        for (const id of ["config/calendar", "config/gantt"])
            assert.deepEqual(views.get(id).counts, { candidates: 6, scheduled: 4, unscheduled: 1, invalid: 1 });
    }
}
