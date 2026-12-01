use jsonschema::{Registry, uri};
use serde_json::Value;

use super::{ProfileError, configuration};

pub(super) enum Children {
    Single,
    List,
    Map,
    None,
}

// Schema-valued keyword positions in the supported Draft 2020-12 dialect,
// including the compatibility keywords defined by its standard meta-schema.
pub(super) fn children(keyword: &str) -> Children {
    match keyword {
        "additionalProperties"
        | "contains"
        | "contentSchema"
        | "else"
        | "if"
        | "items"
        | "not"
        | "propertyNames"
        | "then"
        | "unevaluatedItems"
        | "unevaluatedProperties" => Children::Single,
        "allOf" | "anyOf" | "oneOf" | "prefixItems" => Children::List,
        "$defs" | "definitions" | "dependencies" | "dependentSchemas" | "patternProperties"
        | "properties" => Children::Map,
        _ => Children::None,
    }
}

pub(super) fn schema_fragment(reference: &str) -> bool {
    let Some((_, raw)) = reference.split_once('#') else {
        return true;
    };
    if !raw.starts_with('/') {
        return true; // The offline registry resolves empty fragments and anchors.
    }
    let Ok(uri) = uri::from_str(reference) else {
        return false;
    };
    let Ok(decoded) = uri
        .fragment()
        .expect("reference contains #")
        .decode()
        .to_string()
    else {
        return false;
    };
    let path = &decoded[1..];
    // A boolean or object in examples, enum or const can look exactly like a
    // schema. Its location, including every ancestor, determines its meaning.
    let mut segments = path.split('/');
    while let Some(keyword) = segments.next() {
        match children(keyword) {
            Children::Single => {}
            Children::List => {
                if !segments.next().is_some_and(|index| {
                    index == "0"
                        || (!index.starts_with('0')
                            && !index.is_empty()
                            && index.bytes().all(|b| b.is_ascii_digit()))
                }) {
                    return false;
                }
            }
            Children::Map => {
                let Some(name) = segments.next() else {
                    return false;
                };
                // RFC 6901 permits only ~0 and ~1 as escapes in a token.
                let mut bytes = name.bytes();
                while let Some(byte) = bytes.next() {
                    if byte == b'~' && !matches!(bytes.next(), Some(b'0' | b'1')) {
                        return false;
                    }
                }
            }
            Children::None => return false,
        }
    }
    true
}

// Recover an author location only on error. Saving a full pointer for each
// reference would repeat arbitrarily long shared property names in memory.
fn location(root: &Value, target: &Value) -> Option<String> {
    if std::ptr::eq(root, target) {
        return Some(String::new());
    }
    match root {
        Value::Object(fields) => fields.iter().find_map(|(key, child)| {
            location(child, target).map(|tail| format!("/{}{tail}", super::bundle::token(key)))
        }),
        Value::Array(items) => items.iter().enumerate().find_map(|(index, child)| {
            location(child, target).map(|tail| format!("/{index}{tail}"))
        }),
        _ => None,
    }
}

pub(super) fn check(
    source: &Value,
    id: &str,
    path: &str,
    registry: &Registry<'_>,
) -> Result<(), ProfileError> {
    fn visit(
        schema: &Value,
        base: &str,
        source: &Value,
        path: &str,
        registry: &Registry<'_>,
    ) -> Result<(), ProfileError> {
        let base = schema.get("$id").and_then(Value::as_str).unwrap_or(base);
        for keyword in ["$ref", "$dynamicRef"] {
            let Some(value) = schema.get(keyword) else {
                continue;
            };
            let reference = value.as_str().expect("meta-schema validates references");
            let authored = || {
                let tail = location(source, value).expect("reference belongs to its source");
                format!("{path}{tail}")
            };
            // This static target is also the initial target of a $dynamicRef.
            let resolver = registry.resolver(uri::from_str(base).expect("canonical URI"));
            let resolved = resolver
                .lookup(reference)
                .map_err(|error| super::bundle::reference_error(&authored(), &error))?;
            let target = resolved.contents();
            if !target.is_object() && !target.is_boolean() {
                return Err(configuration(authored(), "reference"));
            }
        }
        for child in jsonschema::Draft::Draft202012.subresources_of(schema) {
            visit(child, base, source, path, registry)?;
        }
        // The standard meta-schema retains schema-valued dependencies for compatibility.
        if let Some(dependencies) = schema.get("dependencies").and_then(Value::as_object) {
            for child in dependencies.values().filter(|value| !value.is_array()) {
                visit(child, base, source, path, registry)?;
            }
        }
        Ok(())
    }
    visit(source, id, source, path, registry)
}

#[cfg(test)]
mod tests {
    use super::super::{ValidationProfile, configuration};
    use serde_json::json;

    #[test]
    fn only_schema_positions_can_be_referenced_across_offline_resources() {
        let rules = json!([{"$id":"https://example.invalid/profiles/main"}]);
        let uri = "https://example.invalid/profiles/catalog";
        let catalog = json!({
            "$defs": {
                "examples": {"$id":"nested", "$defs":{"a/b~c":false}, "examples":[false]},
                "flag": true
            },
            "properties":{"examples":false, "literal~2":{}},
            "const":{"$defs":{"x":true}},
            "enum":[{"$anchor":"fromData","$dynamicAnchor":"fromData","type":"number"}],
            "examples":[{"$ref":"ignored/missing"}],
            "x-unknown":{"properties":{"flag":true}},
            "dependencies":{"oldSchema":true,"oldNames":["flag"]},
            "allOf":[true]
        });
        let resources = json!({uri:catalog}).to_string();
        for (reference, valid) in [
            ("catalog#/$defs/examples", true),
            ("catalog#/properties/examples", true),
            ("catalog#/properties/literal~02", true),
            ("catalog#/properties/literal~2", false),
            ("catalog#%2Fproperties%2Fexamples", true),
            ("nested#/$defs/a~1b%7E0c", true),
            ("catalog#/$defs/examples/$defs/a~1b~0c", true),
            (
                "https://example.invalid/profiles/nested#/$defs/a~1b~0c",
                true,
            ),
            ("catalog#/allOf/0", true),
            ("catalog#/dependencies/oldSchema", true),
            ("catalog#/dependencies/oldNames", false),
            ("catalog#/$defs", false),
            ("catalog#/properties", false),
            ("catalog#/allOf", false),
            ("catalog#/allOf/00", false),
            ("catalog#/const/$defs/x", false),
            ("catalog#/enum/0", false),
            ("catalog#/examples/%30", false),
            ("catalog#/$defs/examples/examples/0", false),
            ("nested#/examples/0", false),
            ("catalog#/x-unknown/properties/flag", false),
            ("catalog#fromData", false),
        ] {
            let mut rules = rules.clone();
            rules[0]["$ref"] = json!(reference);
            let profile = ValidationProfile::new(&rules.to_string(), &resources);
            if valid {
                assert!(profile.is_ok(), "{reference}: {profile:?}");
            } else {
                assert_eq!(
                    profile.unwrap_err(),
                    configuration("/schemas/0/$ref", "reference"),
                    "{reference}"
                );
            }
        }
    }

    #[test]
    fn checks_dynamic_references_and_reports_their_catalog_location() {
        let uri = "https://example.invalid/catalog";
        let mut schema = json!({
            "$defs":{
                "flags":{"$dynamicAnchor":"flags", "type":"boolean"},
                "a/b~c":{"$dynamicRef":"#flags"}
            },
            "default":{"$dynamicAnchor":"data","$ref":"not-a-real-ref"}
        });
        let schemas = json!([{"allOf":[{"$ref":uri}]}]).to_string();
        assert!(ValidationProfile::new(&schemas, &json!({uri:&schema}).to_string()).is_ok());
        for target in ["#data", "#/default", "#/$defs/flags/type"] {
            schema["$defs"]["a/b~c"]["$dynamicRef"] = json!(target);
            let err =
                ValidationProfile::new(&schemas, &json!({uri:&schema}).to_string()).unwrap_err();
            assert_eq!(
                err,
                configuration(
                    "/resources/https:~1~1example.invalid~1catalog/$defs/a~1b~0c/$dynamicRef",
                    "reference"
                )
            );
        }
    }

    #[test]
    fn checks_unused_references_to_bundled_meta_schemas() {
        let uri = "https://json-schema.org/draft/2020-12/schema";
        for (fragment, valid) in [
            ("#/properties/missing", false),
            ("#missing", false),
            ("#/$comment", false),
            ("#/properties/definitions", true),
            ("#meta", true),
        ] {
            let rule = json!([{"$defs":{"unused":{"$ref":format!("{uri}{fragment}")}}}]);
            let result = ValidationProfile::new(&rule.to_string(), "{}");
            if valid {
                assert!(result.is_ok(), "{fragment}: {result:?}");
            } else {
                assert_eq!(
                    result.unwrap_err(),
                    configuration("/schemas/0/$defs/unused/$ref", "reference")
                );
            }
        }
    }

    #[test]
    fn missing_catalog_resource_keeps_its_resource_diagnostic() {
        let schemas =
            json!([{"$defs":{"unused":{"$ref":"https://example.invalid/missing#target"}}}]);
        let err = ValidationProfile::new(&schemas.to_string(), "{}").unwrap_err();
        assert_eq!(
            err,
            configuration(
                "/resources/https:~1~1example.invalid~1missing",
                "missing_resource"
            )
        );
    }

    #[test]
    fn reference_into_annotation_points_to_the_authored_keyword() {
        let rule = json!({"examples":[false], "$ref":"#/examples/0"});
        let err = ValidationProfile::new(&json!([rule]).to_string(), "{}").unwrap_err();
        assert_eq!(err, configuration("/schemas/0/$ref", "reference"));
    }
}
