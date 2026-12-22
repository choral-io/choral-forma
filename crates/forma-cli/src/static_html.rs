use std::collections::BTreeMap;

use forma_core::render::{TableColumnLinkTarget, ViewRenderFieldValue};
use forma_core::routes::{BROWSE_ROUTE_PATH, STATIC_DATA_ROUTE_PATH, VIEWS_ROUTE_PATH};
use forma_core::{
    OperationStatus, StaticSiteDirectory, StaticSiteEntry, StaticSiteEntryVariant, StaticSiteRoute,
    StaticSiteRouteKind, StaticSiteSnapshot, StaticSiteTaxonomy, StaticSiteTaxonomyTerm,
    StaticSiteView, ViewRenderItem, ViewRenderOutput,
};

pub(crate) struct StaticPage {
    pub canonical_route: String,
    pub description: String,
    pub language: String,
    pub output_path: String,
    pub title: String,
    pub body: String,
}

pub(crate) fn render_pages(
    snapshot: &StaticSiteSnapshot,
    root_path: &str,
) -> Result<Vec<StaticPage>, String> {
    let canonical_language = validated_language_tag(&snapshot.workspace.canonical_language)?;
    let entries_by_path = snapshot
        .entries
        .iter()
        .map(|entry| (entry.path.as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    let mut pages = Vec::with_capacity(snapshot.routes.len());

    for route in &snapshot.routes {
        pages.push(route_page(
            snapshot,
            route,
            &entries_by_path,
            root_path,
            &canonical_language,
        )?);
    }
    disambiguate_metadata(&mut pages);
    pages.sort_by(|left, right| left.output_path.cmp(&right.output_path));
    Ok(pages)
}

fn disambiguate_metadata(pages: &mut [StaticPage]) {
    let mut titles = std::collections::BTreeSet::new();
    let mut descriptions = std::collections::BTreeSet::new();
    for page in pages {
        if !titles.insert(page.title.clone()) {
            let base = page.title.clone();
            let mut suffix = 1_usize;
            loop {
                let candidate = if suffix == 1 {
                    format!("{base} · {}", page.canonical_route)
                } else {
                    format!("{base} · {} · {suffix}", page.canonical_route)
                };
                if titles.insert(candidate.clone()) {
                    page.title = candidate;
                    break;
                }
                suffix += 1;
            }
        }
        if !descriptions.insert(page.description.clone()) {
            let base = page.description.clone();
            let mut suffix = 1_usize;
            loop {
                let candidate = if suffix == 1 {
                    format!("{base} Route: {}.", page.canonical_route)
                } else {
                    format!("{base} Route: {} ({suffix}).", page.canonical_route)
                };
                if descriptions.insert(candidate.clone()) {
                    page.description = candidate;
                    break;
                }
                suffix += 1;
            }
        }
    }
}

fn home_page(
    snapshot: &StaticSiteSnapshot,
    root_path: &str,
    canonical_language: &str,
) -> StaticPage {
    StaticPage {
        canonical_route: "/".to_string(),
        description: "Markdown-backed workspace content.".to_string(),
        language: canonical_language.to_string(),
        output_path: "index.html".to_string(),
        title: snapshot
            .workspace
            .home
            .title
            .clone()
            .unwrap_or_else(|| snapshot.workspace.name.clone()),
        body: workspace_home_body(snapshot, root_path),
    }
}

/// The initial HTML also lists the workspace's top-level folders and entries.
fn workspace_home_body(snapshot: &StaticSiteSnapshot, root_path: &str) -> String {
    let home = &snapshot.workspace.home;
    let entry_top = entry_top_id(&home.html);
    let reader = if home.html.trim().is_empty() {
        String::new()
    } else {
        rewrite_home_fragments(&home.html, "/", root_path)
    };
    format!(
        "<article class=\"flex min-w-0 flex-col gap-6\" data-static-entry-id=\"workspace-root\"><header class=\"flex flex-col gap-3\" id=\"{entry_top}\"><p class=\"text-base-content/60 text-sm\">.forma.md</p><h1 class=\"text-3xl font-semibold\">{}</h1><p class=\"text-base-content/60 text-sm/6\">Markdown-backed workspace content.</p></header><div class=\"flex min-w-0 flex-col gap-5\" data-reader=\"markdown\">{reader}</div>{}</article>",
        escape_html(home.title.as_deref().unwrap_or(&snapshot.workspace.name)),
        directory_contents(snapshot, None, root_path),
    )
}

fn route_page(
    snapshot: &StaticSiteSnapshot,
    route: &StaticSiteRoute,
    entries_by_path: &BTreeMap<&str, &StaticSiteEntry>,
    root_path: &str,
    canonical_language: &str,
) -> Result<StaticPage, String> {
    match route.kind {
        StaticSiteRouteKind::Home => Ok(home_page(snapshot, root_path, canonical_language)),
        StaticSiteRouteKind::Entry => {
            let (title, description, body, language) =
                entry_route_content(snapshot, route, root_path, canonical_language)?
                    .ok_or_else(|| format!("static entry route has no entry: {}", route.path))?;
            Ok(page(route, title, description, body, language))
        }
        StaticSiteRouteKind::View => {
            let view = snapshot
                .views
                .iter()
                .find(|view| view.config_id == route.id)
                .ok_or_else(|| format!("static View route has no View: {}", route.path))?;
            Ok(page(
                route,
                view.title.clone().unwrap_or_else(|| view.id.clone()),
                format!("{} workspace View.", view.mode),
                view_body(view, entries_by_path, root_path),
                canonical_language.to_string(),
            ))
        }
        StaticSiteRouteKind::Directory => {
            let directory = snapshot
                .directories
                .iter()
                .find(|directory| directory.directory.path == route.id)
                .ok_or_else(|| format!("missing static directory: {}", route.id))?;
            let intro = directory.directory.introduction.as_ref();
            Ok(page(
                route,
                intro
                    .and_then(|intro| intro.title.clone())
                    .unwrap_or_else(|| directory_name(&route.id).to_string()),
                intro
                    .and_then(|intro| intro.summary.clone())
                    .unwrap_or_else(|| {
                        format!("Pages the workspace includes under {}/.", route.id)
                    }),
                directory_body(snapshot, directory, root_path),
                canonical_language.to_string(),
            ))
        }
        StaticSiteRouteKind::Views => Ok(page(
            route,
            "Views".to_string(),
            "Configured workspace projections.".to_string(),
            view_list(&snapshot.views, root_path),
            canonical_language.to_string(),
        )),
        StaticSiteRouteKind::Taxonomies => Ok(page(
            route,
            "Collections".to_string(),
            "Configured workspace taxonomies and terms.".to_string(),
            taxonomy_list(&snapshot.taxonomies, root_path),
            canonical_language.to_string(),
        )),
        StaticSiteRouteKind::Health => Ok(page(
            route,
            "Health".to_string(),
            "Workspace checks recorded during this static export.".to_string(),
            health_body(snapshot),
            canonical_language.to_string(),
        )),
        StaticSiteRouteKind::Taxonomy => {
            let taxonomy = snapshot
                .taxonomies
                .iter()
                .find(|taxonomy| taxonomy.id == route.id)
                .ok_or_else(|| format!("static taxonomy route has no taxonomy: {}", route.path))?;
            Ok(page(
                route,
                taxonomy.title.clone(),
                taxonomy
                    .description
                    .clone()
                    .unwrap_or_else(|| "Configured workspace taxonomy.".to_string()),
                taxonomy_body(taxonomy, root_path),
                canonical_language.to_string(),
            ))
        }
        StaticSiteRouteKind::TaxonomyTerm => {
            let taxonomy_id = route
                .taxonomy_id
                .as_deref()
                .ok_or_else(|| format!("invalid taxonomy term identity: {}", route.id))?;
            let term_id = &route.id;
            let taxonomy = snapshot
                .taxonomies
                .iter()
                .find(|taxonomy| taxonomy.id == taxonomy_id)
                .ok_or_else(|| format!("static term route has no taxonomy: {}", route.path))?;
            let term = taxonomy
                .terms
                .iter()
                .find(|term| &term.id == term_id)
                .ok_or_else(|| format!("static term route has no term: {}", route.path))?;
            Ok(page(
                route,
                term.title.clone(),
                term.description
                    .clone()
                    .unwrap_or_else(|| format!("Entries classified as {}.", term.title)),
                term_body(term, entries_by_path, root_path),
                canonical_language.to_string(),
            ))
        }
    }
}

fn page(
    route: &StaticSiteRoute,
    title: String,
    description: String,
    body: String,
    language: String,
) -> StaticPage {
    StaticPage {
        canonical_route: route.path.clone(),
        description,
        language,
        output_path: route.output_path.clone(),
        title,
        body,
    }
}

fn entry_route_content(
    snapshot: &StaticSiteSnapshot,
    route: &StaticSiteRoute,
    root_path: &str,
    canonical_language: &str,
) -> Result<Option<(String, String, String, String)>, String> {
    for entry in &snapshot.entries {
        if entry.path == route.id {
            return Ok(Some((
                entry.title.clone().unwrap_or_else(|| entry.path.clone()),
                entry
                    .summary
                    .clone()
                    .unwrap_or_else(|| "Published workspace entry.".to_string()),
                entry_body(entry, root_path, ""),
                canonical_language.to_string(),
            )));
        }
        if let Some(variant) = entry
            .variants
            .iter()
            .find(|variant| variant.path == route.id)
        {
            let language = validated_language_tag(&variant.language)?;
            return Ok(Some((
                variant
                    .title
                    .clone()
                    .unwrap_or_else(|| variant.path.clone()),
                variant
                    .summary
                    .clone()
                    .or_else(|| entry.summary.clone())
                    .unwrap_or_else(|| "Published localized workspace entry.".to_string()),
                variant_body(entry, variant, ""),
                language,
            )));
        }
    }
    Ok(None)
}

fn entry_body(entry: &StaticSiteEntry, root_path: &str, directory_listing: &str) -> String {
    let entry_top = entry_top_id(&entry.html);
    format!(
        "<article class=\"flex min-w-0 flex-col gap-6\" data-static-entry-id=\"{}\"><header class=\"flex flex-col gap-3\" id=\"{entry_top}\"><p class=\"text-base-content/60 text-sm\">{}</p><h1 class=\"text-3xl font-semibold\">{}</h1>{}</header><div class=\"flex min-w-0 flex-col gap-5\" data-reader=\"markdown\">{}</div>{directory_listing}</article>",
        escape_attribute(&entry.id),
        escape_html(&entry.space),
        escape_html(entry.title.as_deref().unwrap_or(&entry.path)),
        optional_summary(entry.summary.as_deref()),
        rewrite_home_fragments(&entry.html, &entry.route_path, root_path),
    )
}

fn variant_body(
    canonical: &StaticSiteEntry,
    variant: &StaticSiteEntryVariant,
    directory_listing: &str,
) -> String {
    let entry_top = entry_top_id(&variant.html);
    format!(
        "<article class=\"flex min-w-0 flex-col gap-6\" data-static-entry-id=\"{}\"><header class=\"flex flex-col gap-3\" id=\"{entry_top}\"><p class=\"text-base-content/60 text-sm\">{} · {}</p><h1 class=\"text-3xl font-semibold\">{}</h1>{}</header><div class=\"flex min-w-0 flex-col gap-5\" data-reader=\"markdown\">{}</div>{directory_listing}</article>",
        escape_attribute(&variant.id),
        escape_html(&canonical.space),
        escape_html(&variant.language),
        escape_html(variant.title.as_deref().unwrap_or(&variant.path)),
        optional_summary(variant.summary.as_deref().or(canonical.summary.as_deref())),
        variant.html,
    )
}

fn entry_top_id(body: &str) -> String {
    // Keep authored heading fragments intact when naming the page header.
    let mut id = "entry-top".to_string();
    while body.contains(&format!(r#" id="{id}""#)) {
        id.push('-');
    }
    id
}

fn rewrite_home_fragments(html: &str, route_path: &str, root_path: &str) -> String {
    if route_path != "/" {
        return html.to_string();
    }
    let canonical_prefix = format!("href=\"{}#", public_href(root_path, route_path));
    html.replace(&canonical_prefix, "href=\"#")
}

fn optional_summary(summary: Option<&str>) -> String {
    summary.map_or_else(String::new, |summary| {
        format!(
            "<p class=\"text-base-content/60 text-sm/6\">{}</p>",
            escape_html(summary)
        )
    })
}

fn entry_list<'a>(entries: impl Iterator<Item = &'a StaticSiteEntry>, root_path: &str) -> String {
    let items = entries
        .map(|entry| {
            format!(
                "<li class=\"list-row\"><div class=\"list-col-grow\"><a class=\"link font-medium\" href=\"{}\">{}</a>{}</div><code class=\"text-base-content/60 text-xs\">{}</code></li>",
                escape_attribute(&public_href(root_path, &entry.route_path)),
                escape_html(entry.title.as_deref().unwrap_or(&entry.path)),
                optional_list_summary(entry.summary.as_deref()),
                escape_html(&entry.path),
            )
        })
        .collect::<String>();
    format!(
        "<section class=\"mt-8\"><h2 class=\"text-xl font-semibold\">Entries</h2><ul class=\"list mt-4\">{items}</ul></section>"
    )
}

fn directory_name(directory: &str) -> &str {
    directory.rsplit('/').next().unwrap_or(directory)
}

fn parent_directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn directory_body(
    snapshot: &StaticSiteSnapshot,
    directory: &StaticSiteDirectory,
    root_path: &str,
) -> String {
    let path = &directory.directory.path;
    let intro = directory.directory.introduction.as_ref();
    let title = intro
        .and_then(|intro| intro.title.as_deref())
        .unwrap_or_else(|| directory_name(path));
    let summary = optional_list_summary(intro.and_then(|intro| intro.summary.as_deref()));
    let contents = directory_contents(snapshot, Some(directory), root_path);
    let body = if intro.is_some() {
        let (before, after) = directory.intro_around_contents();
        if after.is_empty() {
            format!("<article class=\"my-6\" data-reader=\"markdown\">{before}</article>{contents}")
        } else {
            format!(
                "<article class=\"my-6\" data-reader=\"markdown\">{before}{contents}{after}</article>"
            )
        }
    } else {
        contents
    };
    format!(
        "<header class=\"flex flex-col gap-2\"><p class=\"text-base-content/60 text-sm\">Folder</p><h1 class=\"text-3xl font-semibold\">{}</h1>{summary}<code class=\"text-base-content/60 text-xs\" title=\"{}\">{}</code></header>{body}",
        escape_html(title),
        escape_attribute(path),
        escape_html(path),
    )
}

fn directory_contents(
    snapshot: &StaticSiteSnapshot,
    directory: Option<&StaticSiteDirectory>,
    root_path: &str,
) -> String {
    let row = |path: &str, route: &str, title: &str| {
        format!(
            "<li class=\"list-row\"><div class=\"list-col-grow\"><a class=\"link font-medium\" href=\"{}\">{}</a><p class=\"text-base-content/60 text-sm\">{}</p></div></li>",
            escape_attribute(&public_href(root_path, route)),
            escape_html(title),
            escape_html(path),
        )
    };
    let directory = directory.map(|directory| &directory.directory);
    let folders = snapshot
        .directories
        .iter()
        .filter(|child| {
            directory.map_or_else(
                || parent_directory(&child.directory.path).is_empty(),
                |directory| {
                    directory
                        .child_directory_paths
                        .binary_search(&child.directory.path)
                        .is_ok()
                },
            )
        })
        .map(|child| {
            let path = &child.directory.path;
            let title = child
                .directory
                .introduction
                .as_ref()
                .and_then(|intro| intro.title.as_deref())
                .unwrap_or_else(|| directory_name(path));
            row(&format!("{path}/"), &child.directory.route_path, title)
        })
        .collect::<String>();
    let entries = snapshot
        .entries
        .iter()
        .flat_map(|entry| {
            std::iter::once((&entry.path, &entry.route_path, &entry.title)).chain(
                entry
                    .variants
                    .iter()
                    .map(|variant| (&variant.path, &variant.route_path, &variant.title)),
            )
        })
        .filter(|(path, _, _)| {
            directory.map_or_else(
                || parent_directory(path).is_empty(),
                |directory| directory.entry_paths.binary_search(path).is_ok(),
            )
        })
        .map(|(path, route, title)| row(path, route, title.as_deref().unwrap_or(path)))
        .collect::<String>();
    if directory.is_some() && folders.is_empty() && entries.is_empty() {
        return "<p class=\"text-base-content/60 text-sm\">This folder has no included pages.</p>"
            .to_string();
    }
    [("Folders", folders), ("Entries", entries)]
        .into_iter()
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(title, rows)| format!(
            "<section class=\"mt-8\"><h2 class=\"text-xl font-semibold\">{title}</h2><ul class=\"list mt-4\">{rows}</ul></section>"
        ))
        .collect()
}

fn health_body(snapshot: &StaticSiteSnapshot) -> String {
    let status = match snapshot.status {
        OperationStatus::Passed => "Passed",
        OperationStatus::Warning => "Warning",
        OperationStatus::Failed => "Failed",
    };
    let summary = snapshot.summary.diagnostics;
    format!(
        "<header class=\"flex flex-col gap-2\"><h1 class=\"text-3xl font-semibold\">Health</h1><p class=\"text-base-content/60 text-sm\">Workspace checks recorded during this static export.</p></header><section class=\"mt-8\"><h2 class=\"text-xl font-semibold\">Workspace Health</h2><p>Check status: {status}</p><ul><li>Errors: {}</li><li>Warnings: {}</li><li>Informational: {}</li></ul></section>",
        summary.errors, summary.warnings, summary.infos,
    )
}

fn optional_list_summary(summary: Option<&str>) -> String {
    summary.map_or_else(String::new, |summary| {
        format!(
            "<p class=\"text-base-content/60 text-sm\">{}</p>",
            escape_html(summary)
        )
    })
}

fn view_list(views: &[StaticSiteView], root_path: &str) -> String {
    let cards = views
        .iter()
        .map(|view| {
            format!(
                "<li class=\"list-row\"><div class=\"list-col-grow\"><a class=\"link font-medium\" href=\"{}\">{}</a><p class=\"text-base-content/60 text-sm\">{} projection</p></div></li>",
                escape_attribute(&public_href(root_path, &view.route_path)),
                escape_html(view.title.as_deref().unwrap_or(&view.id)),
                escape_html(&view.mode),
            )
        })
        .collect::<String>();
    format!(
        "<header class=\"flex flex-col gap-2\"><p class=\"text-base-content/60 text-sm\">Workspace</p><h1 class=\"text-3xl font-semibold\">Views</h1></header><ul class=\"list mt-8\">{cards}</ul>"
    )
}

fn taxonomy_list(taxonomies: &[StaticSiteTaxonomy], root_path: &str) -> String {
    let items = taxonomies
        .iter()
        .map(|taxonomy| {
            format!(
                "<li class=\"list-row\"><div class=\"list-col-grow\"><a class=\"link font-medium\" href=\"{}\">{}</a>{}</div><span class=\"badge badge-outline badge-sm\">{} terms</span></li>",
                escape_attribute(&public_href(root_path, &taxonomy.route_path)),
                escape_html(&taxonomy.title),
                optional_list_summary(taxonomy.description.as_deref()),
                taxonomy.terms.len(),
            )
        })
        .collect::<String>();
    format!(
        "<header class=\"flex flex-col gap-2\"><p class=\"text-base-content/60 text-sm\">Workspace</p><h1 class=\"text-3xl font-semibold\">Collections</h1></header><ul class=\"list mt-8\">{items}</ul>"
    )
}

fn taxonomy_body(taxonomy: &StaticSiteTaxonomy, root_path: &str) -> String {
    let items = taxonomy
        .terms
        .iter()
        .map(|term| {
            format!(
                "<li class=\"list-row\"><div class=\"list-col-grow\"><a class=\"link font-medium\" href=\"{}\">{}</a>{}</div><span class=\"text-base-content/60 text-sm\">{} entries</span></li>",
                escape_attribute(&public_href(root_path, &term.route_path)),
                escape_html(&term.title),
                optional_list_summary(term.description.as_deref()),
                term.entry_paths.len(),
            )
        })
        .collect::<String>();
    format!(
        "<header class=\"flex flex-col gap-2\"><p class=\"text-base-content/60 text-sm\">Collections</p><h1 class=\"text-3xl font-semibold\">{}</h1>{}</header><ul class=\"list mt-8\">{items}</ul>",
        escape_html(&taxonomy.title),
        optional_summary(taxonomy.description.as_deref()),
    )
}

fn term_body(
    term: &StaticSiteTaxonomyTerm,
    entries_by_path: &BTreeMap<&str, &StaticSiteEntry>,
    root_path: &str,
) -> String {
    let entries = term
        .entry_paths
        .iter()
        .filter_map(|id| entries_by_path.get(id.as_str()).copied());
    format!(
        "<header class=\"flex flex-col gap-2\"><p class=\"text-base-content/60 text-sm\">Collections</p><h1 class=\"text-3xl font-semibold\">{}</h1>{}</header>{}",
        escape_html(&term.title),
        optional_summary(term.description.as_deref()),
        entry_list(entries, root_path),
    )
}

fn view_body(
    view: &StaticSiteView,
    entries_by_path: &BTreeMap<&str, &StaticSiteEntry>,
    root_path: &str,
) -> String {
    let (before, after) = view.prose_around_projection();
    let render_prose = |html: &str| {
        if html.trim().is_empty() {
            String::new()
        } else {
            format!(
                "<div class=\"mt-6 flex min-w-0 flex-col gap-5\" data-reader=\"markdown\">{html}</div>"
            )
        }
    };
    let projection = view
        .projection
        .as_ref()
        .map_or_else(String::new, |projection| {
            projection_html(projection, entries_by_path, root_path)
        });
    format!(
        "<header class=\"flex flex-col gap-2\"><p class=\"text-base-content/60 text-sm\">Views · {}</p><h1 class=\"text-3xl font-semibold\">{}</h1></header>{}<section class=\"mt-8\" aria-label=\"View projection\">{}</section>{}",
        escape_html(&view.mode),
        escape_html(view.title.as_deref().unwrap_or(&view.id)),
        render_prose(before),
        projection,
        render_prose(after),
    )
}

fn projection_html(
    projection: &ViewRenderOutput,
    entries_by_path: &BTreeMap<&str, &StaticSiteEntry>,
    root_path: &str,
) -> String {
    match projection {
        ViewRenderOutput::Gantt { time_zone, nodes, rows, counts, .. } => {
            let by_path: BTreeMap<_, _> = nodes.iter().map(|node| (node.path.as_str(), node)).collect();
            let rows_by_path: BTreeMap<_, _> = rows.iter().map(|row| (row.path.as_str(), row)).collect();
            let link = |path: &str, title: &str| entries_by_path.get(path).map_or_else(|| escape_html(title), |entry| format!("<a class=\"link\" href=\"{}\">{}</a>", escape_attribute(&public_href(root_path, &entry.route_path)), escape_html(title)));
            let items = nodes.iter().map(|node| {
                let interval = rows_by_path.get(node.path.as_str()).map(|row| format!("{}{}", escape_html(&row.range_label(time_zone)), if row.milestone { " · Milestone" } else { "" })).unwrap_or_else(|| match node.status { forma_core::GanttStatus::Invalid => "Invalid interval", _ => "Unscheduled" }.into());
                let progress = node.progress.map_or_else(String::new, |value| format!(" · {value}% complete"));
                let deps = &node.dependencies;
                let predecessors = deps.predecessors.iter().filter_map(|path| by_path.get(path.as_str())).map(|target| format!("<li>{}</li>", link(&target.path, &target.title))).collect::<String>();
                format!("<li>{}<p>{interval}{progress}</p><p>Predecessors (finish to start)</p><ul>{predecessors}</ul><p>{} outside selection · {} unresolved · {} duplicates · {} self references</p></li>", link(&node.path, &node.title), deps.outside_selection, deps.unresolved, deps.duplicates, deps.self_references)
            }).collect::<String>();
            format!("<section aria-label=\"Gantt complete list\"><h2>Timeline entries</h2><p>{} scheduled · {} unscheduled · {} invalid · {}</p><p>Dependencies describe the selected graph only. No scheduling conflicts are computed.</p><ul>{items}</ul></section>", counts.scheduled, counts.unscheduled, counts.invalid, escape_html(time_zone))
        }
        ViewRenderOutput::Calendar { time_zone, events, unscheduled, counts, .. } => {
            let mut groups = BTreeMap::<&str, String>::new();
            let link = |path: &str, title: &str| entries_by_path.get(path).map_or_else(
                || escape_html(title),
                |entry| format!("<a class=\"link\" href=\"{}\">{}</a>", escape_attribute(&public_href(root_path, &entry.route_path)), escape_html(title)));
            for event in events {
                let classification = event.classification.as_ref().map(|c| format!("<p>{}</p>", escape_html(&c.label))).unwrap_or_default();
                groups.entry(&event.first_date).or_default().push_str(&format!("<li>{}{classification}<p>{}</p></li>", link(&event.path, &event.title), escape_html(&event.range_label(time_zone))));
            }
            let agenda = groups.into_iter().map(|(date, items)| format!("<section><h3>{}</h3><ul>{items}</ul></section>", escape_html(date))).collect::<String>();
            let unplanned = unscheduled.iter().map(|entry| {
                let classification = entry.classification.as_ref().map(|c| format!("<p>{}</p>", escape_html(&c.label))).unwrap_or_default();
                format!("<li>{}{classification}</li>", link(&entry.path, &entry.title))
            }).collect::<String>();
            format!("<section aria-label=\"Calendar agenda\"><h2>Agenda</h2><p>{} events · {} unscheduled · {} invalid · {}</p>{agenda}<h3>Unscheduled</h3><ul>{unplanned}</ul></section>", counts.scheduled, counts.unscheduled, counts.invalid, escape_html(time_zone))
        }
        ViewRenderOutput::List { items } => format!(
            "<ul class=\"list\">{}</ul>",
            projection_items(items, entries_by_path, root_path)
        ),
        ViewRenderOutput::Table { columns, items } => {
            let headings = columns
                .iter()
                .map(|column| format!("<th>{}</th>", escape_html(&column.label)))
                .collect::<String>();
            let rows = items
                .iter()
                .map(|item| {
                    let cells = columns
                        .iter()
                        .map(|column| {
                            let row_link = column.link.as_ref().map(|link| match link.target {
                                TableColumnLinkTarget::Entry => item.path.as_str(),
                            });
                            format!(
                                "<td>{}</td>",
                                field_html(item.fields.get(&column.field), row_link, entries_by_path, root_path)
                            )
                        })
                        .collect::<String>();
                    format!("<tr>{cells}</tr>")
                })
                .collect::<String>();
            format!(
                "<div class=\"overflow-x-auto\"><table class=\"table table-sm\"><thead><tr>{headings}</tr></thead><tbody>{rows}</tbody></table></div>"
            )
        }
        ViewRenderOutput::Kanban { columns, .. } => columns
            .iter()
            .map(|column| {
                format!(
                    "<section class=\"card border-base-300 border\"><div class=\"card-body\"><h2 class=\"card-title\">{}</h2><ul class=\"list\">{}</ul></div></section>",
                    escape_html(&column.label),
                    projection_items(&column.items, entries_by_path, root_path),
                )
            })
            .collect::<String>(),
        ViewRenderOutput::Graph { nodes, edges, .. } => {
            let nodes = nodes
                .iter()
                .map(|node| {
                    let href = entries_by_path
                        .values()
                        .find(|entry| entry.path == node.path)
                        .map(|entry| public_href(root_path, &entry.route_path));
                    let title = node.title.as_deref().unwrap_or(&node.path);
                    href.map_or_else(
                        || format!("<li>{}</li>", escape_html(title)),
                        |href| {
                            format!(
                                "<li><a class=\"link\" href=\"{}\">{}</a></li>",
                                escape_attribute(&href),
                                escape_html(title)
                            )
                        },
                    )
                })
                .collect::<String>();
            let edges = edges
                .iter()
                .map(|edge| {
                    format!(
                        "<li><code>{}</code> → <code>{}</code></li>",
                        escape_html(&edge.source_path),
                        escape_html(&edge.target_path)
                    )
                })
                .collect::<String>();
            format!(
                "<div class=\"grid gap-6 md:grid-cols-2\"><section><h2 class=\"text-lg font-semibold\">Nodes</h2><ul class=\"mt-3 list-disc ps-5\">{nodes}</ul></section><section><h2 class=\"text-lg font-semibold\">Links</h2><ul class=\"mt-3 list-disc ps-5\">{edges}</ul></section></div>"
            )
        }
    }
}

fn projection_items(
    items: &[ViewRenderItem],
    entries_by_path: &BTreeMap<&str, &StaticSiteEntry>,
    root_path: &str,
) -> String {
    items
        .iter()
        .map(|item| {
            let entry = entries_by_path
                .values()
                .find(|entry| entry.path == item.path);
            let title = item.title.as_deref().unwrap_or(&item.path);
            let content = entry.map_or_else(
                || escape_html(title),
                |entry| {
                    format!(
                        "<a class=\"link font-medium\" href=\"{}\">{}</a>",
                        escape_attribute(&public_href(root_path, &entry.route_path)),
                        escape_html(title)
                    )
                },
            );
            format!("<li class=\"list-row\"><div class=\"list-col-grow\">{content}</div></li>")
        })
        .collect()
}

fn field_html(
    value: Option<&ViewRenderFieldValue>,
    row_link: Option<&str>,
    entries_by_path: &BTreeMap<&str, &StaticSiteEntry>,
    root_path: &str,
) -> String {
    match value {
        Some(ViewRenderFieldValue::Value { value }) => {
            // Check before joining lists so separators alone cannot become a link.
            if row_link.is_some() && is_blank_table_value(value) {
                return String::new();
            }
            let label = display_value(value);
            match row_link {
                Some(path) if !label.is_empty() => {
                    reference_html(path, &label, entries_by_path, root_path)
                }
                _ => escape_html(&label),
            }
        }
        Some(ViewRenderFieldValue::Reference { reference }) => reference_html(
            &reference.path,
            &reference.title,
            entries_by_path,
            root_path,
        ),
        Some(ViewRenderFieldValue::ReferenceList { references }) => references
            .iter()
            .map(|reference| {
                reference_html(
                    &reference.path,
                    &reference.title,
                    entries_by_path,
                    root_path,
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
        None => String::new(),
    }
}

fn is_blank_table_value(value: &serde_yml::Value) -> bool {
    match value {
        serde_yml::Value::Null => true,
        serde_yml::Value::String(text) => text.trim().is_empty(),
        serde_yml::Value::Sequence(items) => items.iter().all(is_blank_table_value),
        _ => false,
    }
}

fn display_value(value: &serde_yml::Value) -> String {
    match value {
        serde_yml::Value::Null => String::new(),
        serde_yml::Value::String(value) => value.clone(),
        serde_yml::Value::Number(value) => value.to_string(),
        serde_yml::Value::Bool(value) => value.to_string(),
        serde_yml::Value::Sequence(values) => values
            .iter()
            .map(display_value)
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        value => serde_json::to_string(value).unwrap_or_default(),
    }
}

fn reference_html(
    path: &str,
    title: &str,
    entries_by_path: &BTreeMap<&str, &StaticSiteEntry>,
    root_path: &str,
) -> String {
    entries_by_path.get(path).map_or_else(
        || escape_html(title),
        |entry| {
            format!(
                "<a class=\"link\" href=\"{}\">{}</a>",
                escape_attribute(&public_href(root_path, &entry.route_path)),
                escape_html(title)
            )
        },
    )
}

pub(crate) struct PageShellOptions<'a> {
    pub artifact_id: &'a str,
    pub route: Option<&'a StaticSiteRoute>,
    pub base_url: &'a str,
    pub embedded_index: &'a str,
    pub noindex: bool,
    pub page: &'a StaticPage,
    pub root_path: &'a str,
    pub workspace_name: &'a str,
    pub workspace_logo: Option<(&'a str, &'a str)>,
}

pub(crate) fn page_shell(options: PageShellOptions<'_>) -> String {
    let canonical = format!(
        "{}{}",
        options.base_url,
        public_href(options.root_path, &options.page.canonical_route)
    );
    let document_title = if options.page.title == options.workspace_name {
        options.page.title.clone()
    } else {
        format!("{} · {}", options.page.title, options.workspace_name)
    };
    let root_href = public_href(options.root_path, "/");
    let views_href = public_href(options.root_path, VIEWS_ROUTE_PATH);
    let browse_href = public_href(options.root_path, BROWSE_ROUTE_PATH);
    let logo = options
        .workspace_logo
        .map_or_else(String::new, |(path, alt)| {
            format!(
                "<img class=\"size-7\" src=\"{}\" alt=\"{}\" />",
                escape_attribute(path),
                escape_attribute(alt)
            )
        });
    let config = serde_json::json!({
        "runtimeVersion": 1,
        "dataSchemaVersion": crate::site::STATIC_DATA_SCHEMA_VERSION,
        "artifactId": options.artifact_id,
        "baseUrl": options.base_url,
        "dataBaseUrl": public_href(options.root_path, &format!("{STATIC_DATA_ROUTE_PATH}/{}", options.artifact_id)),
        "rootPath": options.root_path,
        "pageRoutePath": options.page.canonical_route,
        "pageTarget": options.route,
    })
    .to_string()
    .replace('<', "\\u003c")
    .replace('\u{2028}', "\\u2028")
    .replace('\u{2029}', "\\u2029");
    let assets = embedded_head_assets(options.embedded_index, options.root_path);
    let robots = if options.noindex {
        "<meta name=\"robots\" content=\"noindex, nofollow\" />"
    } else {
        ""
    };
    format!(
        "<!doctype html><html lang=\"{language}\"><head><meta charset=\"UTF-8\" /><meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" /><title>{title_text}</title><meta name=\"description\" content=\"{description}\" /><link rel=\"canonical\" href=\"{canonical}\" /><meta property=\"og:type\" content=\"website\" /><meta property=\"og:title\" content=\"{title_attribute}\" /><meta property=\"og:description\" content=\"{description}\" /><meta property=\"og:url\" content=\"{canonical}\" /><meta name=\"twitter:card\" content=\"summary\" /><meta name=\"twitter:title\" content=\"{title_attribute}\" /><meta name=\"twitter:description\" content=\"{description}\" />{robots}{assets}<script data-forma-static-workspace type=\"application/json\">{config}</script></head><body><div data-forma-app-root><div class=\"bg-base-100 text-base-content min-h-screen\" data-static-fallback><header class=\"border-base-300 bg-base-100 border-b\"><nav aria-label=\"Primary\" class=\"navbar mx-auto max-w-6xl gap-3 px-4\"><a class=\"navbar-start min-w-0 gap-2 font-semibold\" href=\"{root_href}\">{logo}<span class=\"truncate\">{workspace}</span></a><div class=\"navbar-end gap-1\"><a class=\"btn btn-ghost btn-sm\" href=\"{views_href}\">Views</a><a class=\"btn btn-ghost btn-sm\" href=\"{browse_href}\">Collections</a></div></nav></header><main class=\"mx-auto w-full max-w-6xl px-4 py-10\">{body}</main></div></div></body></html>",
        language = escape_attribute(&options.page.language),
        title_text = escape_html(&document_title),
        title_attribute = escape_attribute(&document_title),
        description = escape_attribute(&options.page.description),
        canonical = escape_attribute(&canonical),
        workspace = escape_html(options.workspace_name),
        body = options.page.body,
    )
}

pub(crate) fn not_found_page(workspace_name: &str, language: &str) -> StaticPage {
    StaticPage {
        canonical_route: "/404.html".to_string(),
        description: "The requested static workspace route was not found.".to_string(),
        language: language.to_string(),
        output_path: "404.html".to_string(),
        title: "Not found".to_string(),
        body: format!(
            "<section class=\"card border-base-300 border\"><div class=\"card-body\"><p class=\"text-base-content/60 text-sm\">{}</p><h1 class=\"card-title\">Not found</h1><p>The requested static workspace route was not found.</p></div></section>",
            escape_html(workspace_name)
        ),
    }
}

pub(crate) fn home_redirect_html(root_path: &str, language: &str) -> String {
    let home = escape_attribute(&public_href(root_path, "/"));
    let language = escape_attribute(language);
    format!(
        "<!doctype html><html lang=\"{language}\"><head><meta charset=\"UTF-8\" /><meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" /><title>Home</title><meta name=\"robots\" content=\"noindex, nofollow\" /><meta http-equiv=\"refresh\" content=\"0; url={home}\" /></head><body><main><a href=\"{home}\">Go to Home</a></main></body></html>"
    )
}

fn validated_language_tag(value: &str) -> Result<String, String> {
    let value = value.trim();
    let mut segments = value.split('-');
    let Some(primary) = segments.next() else {
        return Err("static page language must be a valid language tag".to_string());
    };
    if primary.is_empty()
        || primary.len() > 8
        || !primary.bytes().all(|byte| byte.is_ascii_alphabetic())
    {
        return Err(format!(
            "static page language is not a safe language tag: {value}"
        ));
    }
    if segments.any(|segment| {
        segment.is_empty()
            || segment.len() > 8
            || !segment.bytes().all(|byte| byte.is_ascii_alphanumeric())
    }) {
        return Err(format!(
            "static page language is not a safe language tag: {value}"
        ));
    }
    Ok(value.to_string())
}

fn embedded_head_assets(index: &str, root_path: &str) -> String {
    let Some(head) = index
        .split_once("<head")
        .and_then(|(_, rest)| rest.split_once('>'))
        .map(|(_, rest)| rest)
        .and_then(|rest| rest.split_once("</head>").map(|(head, _)| head))
    else {
        return String::new();
    };
    let mut tags = Vec::new();
    let mut cursor = 0;
    while cursor < head.len() {
        let link = head[cursor..].find("<link").map(|index| cursor + index);
        let script = head[cursor..].find("<script").map(|index| cursor + index);
        let start = match (link, script) {
            (Some(left), Some(right)) => left.min(right),
            (Some(value), None) | (None, Some(value)) => value,
            (None, None) => break,
        };
        if head[start..].starts_with("<link") {
            let Some(end) = head[start..].find('>') else {
                break;
            };
            tags.push(&head[start..=start + end]);
            cursor = start + end + 1;
        } else {
            let Some(end) = head[start..].find("</script>") else {
                break;
            };
            tags.push(&head[start..start + end + "</script>".len()]);
            cursor = start + end + "</script>".len();
        }
    }
    tags.into_iter()
        .filter(|tag| !tag.contains("/src/main."))
        .map(|tag| root_embedded_url(tag, root_path))
        .collect()
}

fn root_embedded_url(tag: &str, root_path: &str) -> String {
    let prefix = if root_path == "/" { "" } else { root_path };
    if tag.contains("=\"./") {
        tag.replace("=\"./", &format!("=\"{prefix}/"))
    } else {
        tag.replace("=\"/", &format!("=\"{prefix}/"))
    }
}

pub(crate) fn public_href(root_path: &str, logical_path: &str) -> String {
    if root_path == "/" {
        logical_path.to_string()
    } else if logical_path == "/" {
        format!("{root_path}/")
    } else {
        format!("{root_path}{logical_path}")
    }
}

pub(crate) fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attribute(value: &str) -> String {
    escape_html(value)
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub(crate) fn sitemap_xml(base_url: &str, root_path: &str, pages: &[StaticPage]) -> String {
    let urls = pages
        .iter()
        .map(|page| {
            let url = format!(
                "{}{}",
                base_url,
                public_href(root_path, &page.canonical_route)
            );
            format!("<url><loc>{}</loc></url>", escape_html(&url))
        })
        .collect::<String>();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{urls}</urlset>\n"
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn gantt_progress_matches_the_shared_wording_fixture() {
        #[derive(serde::Deserialize)]
        struct ProgressLabel {
            progress: Option<u8>,
            label: String,
        }
        let labels: Vec<ProgressLabel> = serde_json::from_str(include_str!(
            "../../../packages/shared/src/fixtures/gantt-progress-labels.json"
        ))
        .unwrap();
        let mut projection: forma_core::ViewRenderOutput = serde_json::from_str(include_str!(
            "../../../packages/shared/src/fixtures/gantt-core.json"
        ))
        .unwrap();
        for expected in labels {
            if let forma_core::ViewRenderOutput::Gantt {
                nodes, rows, edges, ..
            } = &mut projection
            {
                nodes.truncate(1);
                nodes[0].status = forma_core::GanttStatus::Unscheduled;
                nodes[0].progress = expected.progress;
                nodes[0].dependencies.predecessors.clear();
                rows.clear();
                edges.clear();
            }
            let html = super::projection_html(&projection, &std::collections::BTreeMap::new(), "/");
            assert!(html.contains(&format!("<p>Unscheduled{}</p>", expected.label)));
            if expected.progress.is_none() {
                assert!(!html.contains("% complete"));
            }
        }
    }

    #[test]
    fn gantt_list_is_complete_deterministic_and_has_no_unavailable_links() {
        let mut projection: forma_core::ViewRenderOutput = serde_json::from_str(include_str!(
            "../../../packages/shared/src/fixtures/gantt-core.json"
        ))
        .unwrap();
        if let forma_core::ViewRenderOutput::Gantt { nodes, .. } = &mut projection {
            nodes[0].title = "<script>unsafe</script>".into();
        }
        let entries = std::collections::BTreeMap::new();
        let html = super::projection_html(&projection, &entries, "/");
        assert_eq!(html, super::projection_html(&projection, &entries, "/"));
        assert!(html.contains("Gantt complete list"));
        assert!(html.contains("Unscheduled"));
        assert!(html.contains("&lt;script&gt;unsafe&lt;/script&gt;"));
        assert!(!html.contains("<script>"));
        assert!(!html.contains("href="));
        assert!(html.contains("Opening"));
        assert!(html.contains("Invalid interval"));
        assert!(html.contains("Milestone"));
        assert!(html.contains(" · 0% complete"));
        assert!(html.contains(" · 100% complete"));
        assert!(
            html.contains("1 outside selection · 1 unresolved · 1 duplicates · 1 self references")
        );
    }

    #[test]
    fn calendar_core_fixture_renders_complete_mixed_agenda() {
        let projection: forma_core::ViewRenderOutput = serde_json::from_str(include_str!(
            "../../../packages/shared/src/fixtures/calendar-core.json"
        ))
        .unwrap();
        let html = super::projection_html(&projection, &std::collections::BTreeMap::new(), "/");
        assert!(html.contains("4 events · 1 unscheduled · 1 invalid · Asia/Kuala_Lumpur"));
        assert!(html.contains("2028-02-28 – 2028-03-01 · All day"));
        assert!(html.contains("end exclusive"));
        if let forma_core::ViewRenderOutput::Calendar {
            events,
            unscheduled,
            ..
        } = &projection
        {
            for entry in events {
                assert!(html.contains(&entry.title));
                assert!(html.contains(&entry.range_label("Asia/Kuala_Lumpur")));
                assert!(html.contains(&entry.classification.as_ref().unwrap().label));
            }
            for entry in unscheduled {
                assert!(html.contains(&entry.title));
            }
        } else {
            panic!("Expected Calendar projection");
        }
        assert!(!html.contains("href="));
    }
    use super::{
        PageShellOptions, StaticPage, display_value, escape_html, page_shell, projection_html,
        public_href, root_embedded_url, validated_language_tag,
    };
    use forma_core::ViewRenderOutput;
    use serde::Deserialize;
    use serde_yml::Value;
    use std::collections::BTreeMap;

    #[derive(Deserialize)]
    struct StaticFieldDisplayFixture {
        display: String,
        value: Value,
    }

    #[test]
    fn static_html_helpers_escape_and_root_urls() {
        assert_eq!(
            escape_html("<Forma & Friends>"),
            "&lt;Forma &amp; Friends&gt;"
        );
        assert_eq!(public_href("/", "/notes"), "/notes");
        assert_eq!(public_href("/preview", "/"), "/preview/");
        assert_eq!(
            public_href("/preview", "/-/raw/a.png"),
            "/preview/-/raw/a.png"
        );
        assert_eq!(
            root_embedded_url(
                r#"<script type="module" src="./-/assets/app.js"></script>"#,
                "/preview"
            ),
            r#"<script type="module" src="/preview/-/assets/app.js"></script>"#
        );
    }

    #[test]
    fn static_table_links_nonempty_values_to_rows_and_keeps_reference_targets() {
        let entry = |path: &str, route: &str| -> forma_core::StaticSiteEntry {
            serde_json::from_value(serde_json::json!({
                "id": path, "path": path, "routePath": route, "outputPath": "index.html",
                "space": "items", "markdown": "", "html": "", "headings": [],
                "outgoing": [], "backlinks": [], "variants": [], "status": "passed"
            }))
            .unwrap()
        };
        let row = entry("items/a b.md", "/items/a%20b.md");
        let other = entry("items/other.md", "/items/other.md");
        let by_path = BTreeMap::from([(row.path.as_str(), &row), (other.path.as_str(), &other)]);
        let target = serde_json::json!({"path": other.path, "title": "Other & more"});
        let projection: ViewRenderOutput = serde_json::from_value(serde_json::json!({
            "kind": "table",
            "columns": [
                { "field": "label", "label": "Name", "link": { "target": "entry" } },
                { "field": "count", "label": "Count", "link": { "target": "entry" } },
                { "field": "title", "label": "Plain" },
                { "field": "empty", "label": "Empty", "link": { "target": "entry" } },
                { "field": "blank", "label": "Blank", "link": { "target": "entry" } },
                { "field": "blankList", "label": "Blank list", "link": { "target": "entry" } },
                { "field": "mixed", "label": "Mixed", "link": { "target": "entry" } },
                { "field": "ref", "label": "Related", "link": { "target": "entry" } },
                { "field": "refs", "label": "List", "link": { "target": "entry" } }
            ],
            "items": [
                { "path": row.path, "fields": {
                    "label": { "kind": "value", "value": "A < B & C" },
                    "count": { "kind": "value", "value": 0 },
                    "title": { "kind": "value", "value": "Plain text" },
                    "empty": { "kind": "value", "value": [] },
                    "blank": { "kind": "value", "value": " \t\n\u{3000}" },
                    "blankList": { "kind": "value", "value": [" ", null, ["\t", ""]] },
                    "mixed": { "kind": "value", "value": ["  A & B  ", false] },
                    "ref": { "kind": "reference", "reference": target },
                    "refs": { "kind": "referenceList", "references": [target, {"path": "absent.md", "title": "Missing"}] }
                }},
                { "path": "absent.md", "fields": {"label": {"kind": "value", "value": "Unknown <row>"}} }
            ]
        })).unwrap();
        for (root, prefix) in [("/", ""), ("/preview", "/preview")] {
            let html = projection_html(&projection, &by_path, root);
            let row_href = format!(r#"href="{prefix}/items/a%20b.md""#);
            let other_href = format!(r#"href="{prefix}/items/other.md""#);
            assert!(html.contains(&format!("{row_href}>A &lt; B &amp; C</a>")));
            assert!(html.contains(&format!("{row_href}>0</a>")));
            assert!(html.contains("<td>Plain text</td><td></td><td></td><td></td>"));
            assert!(html.contains(&format!("{row_href}>  A &amp; B  , false</a>")));
            assert_eq!(
                html.matches(&format!("{other_href}>Other &amp; more</a>"))
                    .count(),
                2
            );
            assert!(html.contains("</a>, Missing</td>"));
            assert!(html.contains("<td>Unknown &lt;row&gt;</td>"));
            assert_eq!(html.matches("<a ").count(), 5);
        }
    }

    #[test]
    fn static_html_field_values_match_the_static_field_display_fixture() {
        let fixtures: Vec<StaticFieldDisplayFixture> = serde_json::from_str(include_str!(
            "../../../fixtures/forma-validation/samples/projections/static-field-display.json"
        ))
        .unwrap();

        for fixture in fixtures {
            assert_eq!(display_value(&fixture.value), fixture.display);
        }
    }

    #[test]
    fn static_page_shell_escapes_metadata_and_visible_text() {
        let page = StaticPage {
            canonical_route: "/".to_string(),
            description: "\"><script>alert(1)</script>".to_string(),
            language: "zh-Hans".to_string(),
            output_path: "index.html".to_string(),
            title: "Forma \"<unsafe>".to_string(),
            body: "<p>trusted body</p>".to_string(),
        };
        let html = page_shell(PageShellOptions {
            artifact_id: "fixture",
            route: None,
            base_url: "https://example.test",
            embedded_index: "",
            noindex: false,
            page: &page,
            root_path: "/",
            workspace_name: "Workspace \"<unsafe>",
            workspace_logo: None,
        });
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("Forma &quot;&lt;unsafe&gt;"));
        assert!(html.contains("&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains(r#"<html lang="zh-Hans">"#));
        assert!(html.contains(r#"<script data-forma-static-workspace type="application/json">"#));
        assert!(!html.contains("window.__FORMA_STATIC_WORKSPACE__"));
        assert!(html.contains(r#""dataBaseUrl":"/-/data/fixture""#));
    }

    #[test]
    fn static_page_languages_accept_safe_tags_and_reject_markup_or_paths() {
        assert_eq!(validated_language_tag("en-US").unwrap(), "en-US");
        assert_eq!(validated_language_tag("zh-Hans").unwrap(), "zh-Hans");
        for language in ["", "en_US", "en\"><script>", "../en", "en--US"] {
            assert!(validated_language_tag(language).is_err(), "{language}");
        }
    }

    #[test]
    fn calendar_agenda_is_complete_deterministic_and_escapes_titles() {
        let projection: ViewRenderOutput = serde_json::from_value(serde_json::json!({
            "kind": "calendar", "timeZone": "UTC", "firstDayOfWeek": "monday",
            "counts": {"candidates": 2, "scheduled": 1, "unscheduled": 1, "invalid": 0},
            "events": [{"path": "exhibit.md", "title": "<script>unsafe</script>", "temporal": {"kind": "date", "start": "2028-02-29", "endExclusive": "2028-03-02"}, "firstDate": "2028-02-29", "afterLastDate": "2028-03-02"}],
            "unscheduled": [{"path": "later.md", "title": "Later"}]
        })).unwrap();
        let html = projection_html(&projection, &BTreeMap::new(), "/");
        assert_eq!(html, projection_html(&projection, &BTreeMap::new(), "/"));
        assert!(html.contains("2028-02-29 – 2028-03-01 · All day"));
        assert!(html.contains("&lt;script&gt;unsafe&lt;/script&gt;"));
        assert!(!html.contains("<script>"));
        assert!(html.contains("Later"));
        assert!(html.contains("1 events · 1 unscheduled · 0 invalid"));
    }
}
