use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    sync::LazyLock,
};

use jsonschema::{ReferencingError, Registry, Uri, Validator, error::ValidationErrorKind, uri};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    ProfileError, configuration,
    references::{self, Children, children},
};
use crate::{contracts::offline_validator, values::MAX_BYTES};

const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";
// Anonymous resources need distinct base URIs so that their local fragments remain local.
const INTERNAL: &str = "urn:choral:flows-dsl:bundle:";
static GRAMMAR: LazyLock<(Value, String)> = LazyLock::new(|| {
    let grammar = serde_json::from_str(include_str!("../../contract/definition.schema.json"))
        .expect("bundled Definition Schema is valid JSON");
    let id = content_id("definition", &grammar);
    (grammar, id)
});
// Validate the supplied schemas as documents before following references. The
// meta-schema marks keyword values such as pattern and $ref with syntax formats.
// Checking those here retains their original configuration locations.
static META: LazyLock<Validator> = LazyLock::new(|| {
    offline_validator()
        .should_validate_formats(true)
        .build(&json!({"$ref":DIALECT}))
        .expect("the bundled Draft 2020-12 meta-schema compiles offline")
});

struct Source {
    uri: Uri<String>,
    path: String,
    schema: Value,
}

// Ajv 8 can recurse into the wrong root when an embedded resource delegates
// through a root $ref. A neutral sibling makes it evaluate that $ref in its
// own resource. Add this only to the export, after checking authored pointers.
fn prepare_editor_resource(schema: &mut Value) {
    let Some(fields) = schema.as_object_mut() else {
        return;
    };
    for (key, value) in fields.iter_mut() {
        match children(key) {
            Children::Single => prepare_editor_resource(value),
            Children::List => {
                if let Some(items) = value.as_array_mut() {
                    items.iter_mut().for_each(prepare_editor_resource);
                }
            }
            Children::Map => {
                if let Some(items) = value.as_object_mut() {
                    items.values_mut().for_each(prepare_editor_resource);
                }
            }
            Children::None => {}
        }
    }
    if fields.contains_key("$id") && fields.contains_key("$ref") && !fields.contains_key("allOf") {
        fields.insert("allOf".into(), json!([true]));
    }
}

pub(super) fn token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

// Other exports can be registered in the same editor. Name each generated
// resource by its contents, independently of JSON object member order.
fn content_id(kind: &str, schema: &Value) -> String {
    let mut sorted = schema.clone();
    sorted.sort_all_objects();
    let digest = Sha256::digest(sorted.to_string().as_bytes());
    let mut id = format!("{INTERNAL}{kind}:");
    for byte in digest {
        write!(id, "{byte:02x}").expect("writing to a String is infallible");
    }
    id
}

pub(super) fn reference_error(path: &str, err: &ReferencingError) -> ProfileError {
    if let ReferencingError::Unretrievable { uri, .. } = err {
        configuration(format!("/resources/{}", token(uri)), "missing_resource")
    } else {
        configuration(path, "reference")
    }
}

fn absolute(id: &str, path: &str) -> Result<Uri<String>, ProfileError> {
    if id.contains('#') || Uri::parse(id).is_err() {
        return Err(configuration(path, "resource"));
    }
    uri::from_str(id).map_err(|_| configuration(path, "resource"))
}

fn reserved(id: &str) -> bool {
    id.starts_with(INTERNAL)
        || id == "json-schema:///"
        || id.starts_with("https://json-schema.org/")
        || id.starts_with("http://json-schema.org/")
}

struct Identities {
    ids: BTreeSet<String>,
    // Relative resource IDs can expand repeatedly against a long parent URI.
    remaining: usize,
}

impl Identities {
    fn set_uri(&mut self, value: &mut Value, id: &str, path: &str) -> Result<(), ProfileError> {
        let growth = id.len().saturating_sub(value.as_str().map_or(0, str::len));
        self.remaining = self
            .remaining
            .checked_sub(growth)
            .ok_or_else(|| configuration(path, "size"))?;
        *value = Value::from(id);
        Ok(())
    }

    fn add(&mut self, id: &str, path: &str) -> Result<(), ProfileError> {
        if !self.ids.insert(id.to_owned()) {
            return Err(configuration(path, "duplicate_uri"));
        }
        Ok(())
    }

    // Walk only subschemas; annotations such as examples and const contain literal instance data.
    fn walk(
        &mut self,
        schema: &mut Value,
        base: &Uri<String>,
        named: bool,
        path: &str,
        anchors: &mut BTreeSet<String>,
        root: bool,
    ) -> Result<(), ProfileError> {
        let Some(fields) = schema.as_object_mut() else {
            return Ok(());
        };
        if fields
            .get("$schema")
            .and_then(Value::as_str)
            .is_some_and(|dialect| dialect.strip_suffix('#').unwrap_or(dialect) != DIALECT)
        {
            return Err(configuration(format!("{path}/$schema"), "dialect"));
        }
        let mut local_anchors = BTreeSet::new();
        let mut local_uri;
        let new_scope = !root && fields.contains_key("$id");
        let (base, anchors) = if new_scope {
            let id_path = format!("{path}/$id");
            let raw = fields["$id"]
                .as_str()
                .ok_or_else(|| configuration(&id_path, "resource"))?;
            if !named && Uri::parse(raw).is_err() {
                return Err(configuration(id_path, "resource"));
            }
            local_uri = uri::resolve_against(&base.borrow(), raw)
                .map_err(|_| configuration(&id_path, "resource"))?;
            if local_uri.fragment().is_some_and(|f| !f.as_str().is_empty()) {
                return Err(configuration(id_path, "resource"));
            }
            local_uri.set_fragment(None);
            if reserved(local_uri.as_str()) {
                return Err(configuration(id_path, "duplicate_uri"));
            }
            self.add(local_uri.as_str(), &id_path)?;
            self.set_uri(&mut fields["$id"], local_uri.as_str(), &id_path)?;
            (&local_uri, &mut local_anchors)
        } else {
            (base, anchors)
        };
        for key in ["$anchor", "$dynamicAnchor"] {
            if let Some(name) = fields.get(key).and_then(Value::as_str)
                && !anchors.insert(name.to_owned())
            {
                return Err(configuration(format!("{path}/{key}"), "duplicate_anchor"));
            }
        }
        let named = named || new_scope;
        for (key, value) in fields {
            match (key.as_str(), children(key)) {
                ("$ref" | "$dynamicRef", _) => {
                    let keyword_path = format!("{path}/{key}");
                    let raw = value
                        .as_str()
                        .ok_or_else(|| configuration(&keyword_path, "reference"))?;
                    if raw.is_empty() {
                        self.set_uri(value, "#", &keyword_path)?;
                    } else if let Some(authored_fragment) = raw.strip_prefix('#') {
                        // Some editor registries compare named anchors literally. Keep
                        // local fragments short and normalize spellings such as #%61.
                        let normalized = uri::from_str(raw)
                            .map_err(|_| configuration(&keyword_path, "reference"))?;
                        let fragment = normalized.fragment().expect("input starts with #");
                        if authored_fragment != fragment.as_str() {
                            self.set_uri(value, &format!("#{}", fragment.as_str()), &keyword_path)?;
                        }
                    } else {
                        if !named && Uri::parse(raw).is_err() {
                            return Err(configuration(keyword_path, "reference"));
                        }
                        let resolved = uri::resolve_against(&base.borrow(), raw)
                            .map_err(|_| configuration(&keyword_path, "reference"))?;
                        if resolved.as_str().starts_with(INTERNAL)
                            || resolved.strip_fragment().as_str() == "json-schema:///"
                        {
                            return Err(configuration(keyword_path, "reference"));
                        }
                        self.set_uri(value, resolved.as_str(), &keyword_path)?;
                    }
                    // A percent-encoded slash also separates JSON Pointer tokens.
                    // Spell it literally so consumers recognize the pointer before decoding it.
                    let normalized = value.as_str().expect("normalized reference");
                    if let Some((id, fragment)) = normalized.split_once('#')
                        && (fragment.starts_with('/') || fragment.starts_with("%2F"))
                        && fragment.contains("%2F")
                    {
                        let canonical = format!("{id}#{}", fragment.replace("%2F", "/"));
                        self.set_uri(value, &canonical, &keyword_path)?;
                    }
                    if !references::schema_fragment(value.as_str().expect("normalized reference")) {
                        return Err(configuration(keyword_path, "reference"));
                    }
                }
                (_, Children::Single) => {
                    self.walk(value, base, named, &format!("{path}/{key}"), anchors, false)?;
                }
                (_, Children::List) => {
                    if let Some(children) = value.as_array_mut() {
                        for (index, child) in children.iter_mut().enumerate() {
                            self.walk(
                                child,
                                base,
                                named,
                                &format!("{path}/{key}/{index}"),
                                anchors,
                                false,
                            )?;
                        }
                    }
                }
                (_, Children::Map) => {
                    if let Some(children) = value.as_object_mut() {
                        for (name, child) in children {
                            if key != "dependencies" || !child.is_array() {
                                self.walk(
                                    child,
                                    base,
                                    named,
                                    &format!("{path}/{key}/{}", token(name)),
                                    anchors,
                                    false,
                                )?;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn source(
        &mut self,
        schema: &Value,
        uri: Uri<String>,
        named: bool,
        path: String,
    ) -> Result<Source, ProfileError> {
        META.validate(schema)
            .map_err(|err| configuration(format!("{path}{}", err.instance_path()), "schema"))?;
        self.add(uri.as_str(), &path)?;
        let mut schema = schema.clone();
        if schema.is_object() {
            let id_path = format!("{path}/$id");
            if let Some(id) = schema.get("$id").and_then(Value::as_str) {
                let declared = uri::resolve_against(&uri.borrow(), id)
                    .map_err(|_| configuration(&id_path, "resource"))?;
                if declared.as_str().trim_end_matches('#') != uri.as_str() {
                    return Err(configuration(id_path, "resource"));
                }
            }
            self.set_uri(&mut schema["$id"], uri.as_str(), &id_path)?;
            self.walk(&mut schema, &uri, named, &path, &mut BTreeSet::new(), true)?;
        }
        Ok(Source { uri, path, schema })
    }
}

pub(super) fn build(
    profiles: &[Value],
    resources: &Map<String, Value>,
) -> Result<(String, Vec<Validator>), ProfileError> {
    let mut ids = Identities {
        ids: BTreeSet::new(),
        remaining: 4 * MAX_BYTES,
    };
    let (grammar, grammar_id) = &*GRAMMAR;
    let mut sources = vec![ids.source(grammar, absolute(grammar_id, "")?, false, String::new())?];
    let mut anonymous = BTreeMap::new();
    let mut profile_sources = Vec::with_capacity(profiles.len());
    for (index, schema) in profiles.iter().enumerate() {
        let path = format!("/schemas/{index}");
        let name = schema.get("$id").and_then(Value::as_str);
        let uri = match name {
            Some(id) => {
                let path = format!("{path}/$id");
                let uri = absolute(id.trim_end_matches('#'), &path)?;
                if reserved(uri.as_str()) {
                    return Err(configuration(path, "duplicate_uri"));
                }
                uri
            }
            None => {
                let id = content_id("profile", schema);
                if let Some(&source_index) = anonymous.get(&id) {
                    profile_sources.push(source_index);
                    continue;
                }
                let uri = absolute(&id, &path)?;
                anonymous.insert(id, sources.len());
                uri
            }
        };
        profile_sources.push(sources.len());
        sources.push(ids.source(schema, uri, name.is_some(), path)?);
    }
    for (id, schema) in resources {
        let path = format!("/resources/{}", token(id));
        let uri = absolute(id, &path)?;
        if reserved(uri.as_str()) {
            return Err(configuration(path, "duplicate_uri"));
        }
        sources.push(ids.source(schema, uri, true, path)?);
    }
    // Registry::new uses the referencing library's no-I/O retriever. Keep boolean resources
    // in their authored form here so a pointer into a wrapper is never an addressable schema.
    let registry = Registry::new()
        .extend(
            sources
                .iter()
                .map(|source| (source.uri.as_str(), &source.schema)),
        )
        .and_then(|builder| builder.prepare())
        .map_err(|err| reference_error("/resources", &err))?;
    for source in &sources {
        references::check(&source.schema, source.uri.as_str(), &source.path, &registry)?;
    }
    let mut validators = Vec::with_capacity(profiles.len());
    let mut all = vec![json!({"$ref":grammar_id})];
    for index in profile_sources {
        let source = &sources[index];
        all.push(json!({"$ref":source.uri.as_str()}));
        let validator = offline_validator()
            .with_registry(&registry)
            .with_base_uri(source.uri.as_str())
            .build(&source.schema)
            .map_err(|err| match err.kind() {
                ValidationErrorKind::Referencing(reference) => {
                    reference_error(&source.path, reference)
                }
                // Compilation can return a pointer relative to a referenced resource
                // without reporting that resource's URI. Only the profile is certain.
                _ => configuration(&source.path, "schema"),
            })?;
        validators.push(validator);
    }
    drop(registry);
    let mut defs = Map::new();
    for (i, mut source) in sources.into_iter().enumerate() {
        let embedded = if source.schema.is_boolean() {
            json!({"$id":source.uri.as_str(),"allOf":[source.schema]})
        } else {
            prepare_editor_resource(&mut source.schema);
            source.schema
        };
        defs.insert(format!("resource-{i}"), embedded);
    }
    let document = json!({"$schema":DIALECT,"allOf":all,"$defs":defs}).to_string();
    if document.len() > 4 * MAX_BYTES {
        return Err(configuration("/schemas", "size"));
    }
    Ok((document, validators))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anonymous_identity_survives_reordering_and_repeated_inputs() {
        let rule = json!({"$ref":"#/$defs/check","$defs":{"check":{"$id":"urn:test:check","type":"object"}}});
        let other_spelling: Value = serde_json::from_str(
            r##"{ "$defs": {"check": {"type": "object", "$id": "urn:test:check"}}, "$ref": "#/$defs/check" }"##,
        )
        .unwrap();
        let schemas = [rule, Value::Bool(false), other_spelling.clone()];
        let (first, validators) = build(&schemas, &Map::new()).unwrap();
        assert_eq!(validators.len(), 3);
        assert_eq!(first, build(&schemas, &Map::new()).unwrap().0);
        let first: Value = serde_json::from_str(&first).unwrap();
        let (second, _) = build(&[Value::Bool(false), other_spelling], &Map::new()).unwrap();
        let second: Value = serde_json::from_str(&second).unwrap();
        assert_eq!(first["allOf"][0], second["allOf"][0]);
        assert_eq!(first["allOf"][1], first["allOf"][3]);
        assert_eq!(first["allOf"][1], second["allOf"][2]);
        assert_eq!(first["allOf"][2], second["allOf"][1]);
    }

    #[test]
    fn exports_share_an_offline_registry_without_changing_their_rules() {
        let allow: Value =
            serde_json::from_str(&build(&[Value::Bool(true)], &Map::new()).unwrap().0).unwrap();
        let deny: Value =
            serde_json::from_str(&build(&[Value::Bool(false)], &Map::new()).unwrap().0).unwrap();
        let doc: Value =
            serde_json::from_str(include_str!("../../examples/input-contracts.json")).unwrap();
        for roots in [
            [("urn:example:allow", &allow), ("urn:example:deny", &deny)],
            [("urn:example:deny", &deny), ("urn:example:allow", &allow)],
        ] {
            let registry = Registry::new().extend(roots).unwrap().prepare().unwrap();
            for (uri, expected) in [("urn:example:allow", true), ("urn:example:deny", false)] {
                let validator = offline_validator()
                    .with_registry(&registry)
                    .build(&json!({"$ref": uri}))
                    .unwrap();
                assert_eq!(validator.is_valid(&doc), expected, "{uri}");
            }
        }
    }

    #[test]
    fn invalid_referenced_keyword_points_to_its_authored_source() {
        let catalog = Map::from_iter([("urn:pat".into(), json!({"pattern":"["}))]);
        let err = build(&[json!({"$ref":"urn:pat"})], &catalog).unwrap_err();
        assert_eq!(err, configuration("/resources/urn:pat/pattern", "schema"));
        let nested = json!({"$id":"urn:profile","$defs":{"a/b":{"$id":"urn:pat","pattern":"["}}});
        let err = build(&[json!({"$ref":"urn:pat"}), nested], &Map::new()).unwrap_err();
        assert_eq!(
            err,
            configuration("/schemas/1/$defs/a~1b/pattern", "schema")
        );
    }

    #[test]
    fn boolean_catalog_resources_have_no_addressable_wrapper_internals() {
        let uri = "https://example.invalid/schemas/flag";
        for value in [true, false] {
            let catalog = Map::from_iter([(uri.into(), Value::Bool(value))]);
            let (bundle, validators) = build(&[json!({"$ref":uri})], &catalog).unwrap();
            let doc: Value =
                serde_json::from_str(include_str!("../../examples/input-contracts.json")).unwrap();
            let bundled = serde_json::from_str(&bundle).unwrap();
            assert_eq!(
                offline_validator().build(&bundled).unwrap().is_valid(&doc),
                value
            );
            assert_eq!(validators[0].is_valid(&doc), value);
            assert!(build(&[json!({"$ref":format!("{uri}#/allOf/0")})], &catalog).is_err());
        }
    }

    #[test]
    fn only_schema_positions_establish_resource_identities() {
        let local = json!({"$schema":format!("{DIALECT}#"),"$defs":{"item":{"$anchor":"item","type":"object"}},"$ref":"#%69tem"});
        let (bundle, _) = build(&[local], &Map::new()).unwrap();
        assert!(bundle.contains("\"$ref\":\"#item\""));
        let annotation = json!({"$id":"relative", "$schema":"other", "$ref":"missing"});
        let named = json!({
            "$id":"https://example.invalid/profiles/roles",
            "$defs":{"record":{"$id":"record","$anchor":"entry","type":"object"}},
            "$ref":"record#entry",
            "examples":[annotation]
        });
        assert!(build(std::slice::from_ref(&named), &Map::new()).is_ok());
        let mut collision = named.clone();
        collision["$defs"]["other"] = json!({"$id":"record"});
        assert!(matches!(
            build(&[collision], &Map::new()),
            Err(ProfileError::Configuration {
                code: "duplicate_uri",
                ..
            })
        ));
        for invalid in [
            json!({"$schema":"http://json-schema.org/draft-07/schema#"}),
            json!({"$ref":"sibling.json"}),
        ] {
            assert!(build(&[invalid], &Map::new()).is_err());
        }
    }
}
