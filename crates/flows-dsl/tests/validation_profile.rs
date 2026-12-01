use flows_dsl::{ProfileError, ValidationProfile, validate_definition, validate_execution};
use serde_json::{Value, json};

const WORKFLOW: &str = include_str!("../examples/input-contracts.json");
const PURE: &str = include_str!("../examples/boolean-handoff.yaml");
const APPLICATION: &str = include_str!("../examples/validation-profile/application.schema.json");
const RESOURCES: &str = include_str!("../examples/validation-profile/resources.json");
const ROLES: &str = "review.example.org/allowed-roles";

fn workflow() -> Value {
    serde_json::from_str(WORKFLOW).unwrap()
}

fn application_profile() -> ValidationProfile {
    ValidationProfile::new(&format!("[{APPLICATION}]"), RESOURCES).unwrap()
}

fn editor(profile: &ValidationProfile) -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(profile.authoring_schema()).unwrap();
    jsonschema::draft202012::new(&schema).unwrap()
}

#[test]
fn empty_and_boolean_profiles_apply_to_the_whole_document() {
    let no_rules = ValidationProfile::new("[]", "{}").unwrap();
    assert_eq!(
        no_rules.validate_definition(PURE).unwrap(),
        validate_definition(PURE).unwrap()
    );
    let mut doc = workflow();
    doc["metadata"] = json!([null, false, {"$ref":"ordinary data"}]);
    doc["definition"]["metadata"] = json!("note");
    doc["definition"]["steps"][0]["metadata"] = Value::Null;
    let source = doc.to_string();
    for profile in [no_rules, ValidationProfile::new("[true]", "{}").unwrap()] {
        assert!(editor(&profile).is_valid(&doc));
        assert_eq!(
            profile.validate_execution(&source).unwrap(),
            validate_execution(&source).unwrap()
        );
    }

    let rejected = ValidationProfile::new("[true,false]", "{}").unwrap();
    assert!(!editor(&rejected).is_valid(&doc));
    assert!(matches!(
        rejected.validate_definition(PURE),
        Err(ProfileError::Violation { index: 1, .. })
    ));
    assert!(matches!(
        rejected.validate_execution(&source),
        Err(ProfileError::Violation { index: 1, .. })
    ));
}

#[test]
fn diagram_profile_checks_step_metadata_in_admission_and_the_editor() {
    const RULE: &str = include_str!("../examples/validation-profile/diagram-editor.schema.json");
    const POSITION: &str = "diagram.example.org/position";
    const COLLAPSED: &str = "diagram.example.org/collapsed";
    let profile = ValidationProfile::new(&format!("[{RULE}]"), "{}").unwrap();
    let editor = editor(&profile);
    let base = workflow();
    for (metadata, valid) in [
        (Value::Null, true),
        (json!([1]), true),
        (json!({"unknown":false}), true),
        (json!({POSITION:{"x":120,"y":80}, COLLAPSED:false}), true),
        (json!({POSITION:{"x":"120","y":80}}), false),
        (json!({POSITION:{"x":120}}), false),
        (json!({POSITION:{"x":120,"y":80,"z":1}}), false),
        (json!({COLLAPSED:"false"}), false),
    ] {
        let mut doc = base.clone();
        doc["definition"]["steps"][0]["metadata"] = metadata;
        let source = doc.to_string();
        assert!(validate_execution(&source).is_ok());
        assert_eq!(profile.validate_execution(&source).is_ok(), valid, "{doc}");
        assert_eq!(editor.is_valid(&doc), valid, "{doc}");
    }
    let mut doc = base;
    assert!(profile.validate_execution(&doc.to_string()).is_ok());
    assert!(editor.is_valid(&doc));
    doc["definition"]["steps"][0]["unexpected"] = json!(true);
    assert!(matches!(
        profile.validate_execution(&doc.to_string()),
        Err(ProfileError::Definition(_))
    ));
    assert!(!editor.is_valid(&doc));
}

#[test]
fn application_diagrams_require_nonblank_roles_only_on_top_level_watchers() {
    let profile = application_profile();
    let editor = editor(&profile);
    let mut doc = workflow();
    for unrelated in [
        Value::Null,
        json!({"other.example.org/flag":false}),
        json!({"diagram.example.org/type":"map"}),
    ] {
        doc["metadata"] = unrelated;
        assert!(editor.is_valid(&doc));
        assert!(profile.validate_execution(&doc.to_string()).is_ok());
    }
    doc["metadata"] = json!({"diagram.example.org/type":"application"});
    for (metadata, valid) in [
        (None, false),
        (Some(json!({})), false),
        (Some(json!({ROLES:false})), false),
        (Some(json!({ROLES:"  \t"})), false),
        (
            Some(json!({ROLES:"reviewer","other.example.org/theme":null})),
            true,
        ),
    ] {
        if let Some(value) = metadata {
            doc["definition"]["steps"][1]["metadata"] = value;
        }
        assert_eq!(editor.is_valid(&doc), valid, "{doc}");
        assert_eq!(
            profile.validate_execution(&doc.to_string()).is_ok(),
            valid,
            "{doc}"
        );
    }
    assert!(
        !doc["definition"]["steps"][0]
            .as_object()
            .unwrap()
            .contains_key("metadata")
    );
}

#[test]
fn diagnostics_name_the_profile_instance_pointer_and_schema_keyword() {
    let profile = ValidationProfile::new(&format!("[true,{APPLICATION}]"), RESOURCES).unwrap();
    let mut doc = workflow();
    doc["metadata"] = json!({"diagram.example.org/type":"application"});
    doc["definition"]["steps"][1]["metadata"] = json!({});
    let missing = profile.validate_execution(&doc.to_string()).unwrap_err();
    assert!(
        matches!(missing, ProfileError::Violation {index:1, ref instance_path, ref schema_path, ..}
        if instance_path == "/definition/steps/1/metadata/review.example.org~1allowed-roles"
        && schema_path.ends_with("/required")),
        "{missing:?}"
    );
    doc["definition"]["steps"][1]["metadata"][ROLES] = Value::from("");
    let malformed = profile.validate_execution(&doc.to_string()).unwrap_err();
    assert!(
        matches!(malformed, ProfileError::Violation { index:1, ref instance_path, ref schema_location, ..}
        if instance_path == "/definition/steps/1/metadata/review.example.org~1allowed-roles"
        && schema_location.as_deref() == Some("https://schemas.example.invalid/profiles/role-list.schema.json#/pattern")),
        "{malformed:?}"
    );
}

#[test]
fn missing_fields_report_the_authored_requirement() {
    for (keyword, requirement) in [
        ("required", json!({"required":["b/c"]})),
        (
            "dependentRequired",
            json!({"dependentRequired":{"a":["b/c"]}}),
        ),
    ] {
        let schemas = r#"[{"properties":{"metadata":{"$ref":"urn:example:requirements"}}}]"#;
        let catalog = json!({"urn:example:requirements": requirement});
        let profile = ValidationProfile::new(schemas, &catalog.to_string()).unwrap();
        let mut doc = workflow();
        doc["metadata"] = json!({});
        assert_eq!(
            profile.validate_execution(&doc.to_string()).is_ok(),
            keyword == "dependentRequired"
        );
        doc["metadata"] = json!({"a":true});
        let err = profile.validate_execution(&doc.to_string()).unwrap_err();
        assert_eq!(
            err,
            ProfileError::Violation {
                index: 0,
                instance_path: "/metadata/b~1c".into(),
                schema_path: format!("/{keyword}"),
                schema_location: Some(format!("urn:example:requirements#/{keyword}")),
                keyword: keyword.into()
            }
        );
    }
}

#[test]
fn property_name_errors_identify_the_member_and_the_resolved_assertion() {
    let name_rule = json!({"pattern": "^prefix/"});
    let resource = "urn:example:metadata-name";
    let catalog = json!({resource: name_rule}).to_string();
    for (rule, expected_location) in [
        (
            name_rule,
            "urn:example:keys#/properties/metadata/propertyNames/pattern",
        ),
        (
            json!({"$ref": resource}),
            "urn:example:metadata-name#/pattern",
        ),
    ] {
        let schemas = json!([true, {
            "$id": "urn:example:keys", "properties": {"metadata": {"propertyNames": rule}}
        }]);
        let profile = ValidationProfile::new(&schemas.to_string(), &catalog).unwrap();
        let mut doc = workflow();
        doc["metadata"] = json!({"prefix/valid": true});
        assert!(profile.validate_execution(&doc.to_string()).is_ok());
        for (key, path) in [
            ("extra/typo~", "/metadata/extra~1typo~0"),
            ("", "/metadata/"),
        ] {
            doc["metadata"][key] = Value::Null;
            let error = profile.validate_execution(&doc.to_string()).unwrap_err();
            assert_eq!(
                error,
                ProfileError::Violation {
                    index: 1,
                    instance_path: path.into(),
                    schema_path: expected_location.split_once('#').unwrap().1.into(),
                    schema_location: Some(expected_location.into()),
                    keyword: "propertyNames".into(),
                }
            );
            doc["metadata"].as_object_mut().unwrap().remove(key);
        }
    }
}

#[test]
fn a_false_property_names_rule_reports_the_first_member_in_both_entry_points() {
    let resources = json!({
        "urn:example:no-name": false,
        "urn:example:no-members": {"propertyNames": false}
    });
    for (rule, location) in [
        (
            json!({"propertyNames": false}),
            "urn:example:keys#/properties/metadata/propertyNames",
        ),
        (
            json!({"propertyNames": {"$ref": "urn:example:no-name"}}),
            "urn:example:no-name#",
        ),
        (
            json!({"$ref": "urn:example:no-members"}),
            "urn:example:no-members#/propertyNames",
        ),
        (
            json!({"allOf": [{"$dynamicRef": "urn:example:no-members"}]}),
            "urn:example:no-members#/propertyNames",
        ),
    ] {
        let schemas = json!([true, {"$id": "urn:example:keys", "properties": {"metadata": rule}}]);
        let profile = ValidationProfile::new(&schemas.to_string(), &resources.to_string()).unwrap();
        for metadata in [json!({}), Value::Null] {
            let source = format!("{PURE}\nmetadata: {metadata}");
            assert!(profile.validate_definition(&source).is_ok());
            assert!(profile.validate_execution(&source).is_ok());
        }
        for (metadata, pointer) in [
            (json!({"e/o~": 1, "later": 2}), "/metadata/e~1o~0"),
            (json!({"": 1}), "/metadata/"),
        ] {
            let source = format!("{PURE}\nmetadata: {metadata}");
            let expected = ProfileError::Violation {
                index: 1,
                instance_path: pointer.into(),
                schema_path: location.split_once('#').unwrap().1.into(),
                schema_location: Some(location.into()),
                keyword: "propertyNames".into(),
            };
            assert_eq!(profile.validate_definition(&source).unwrap_err(), expected);
            assert_eq!(profile.validate_execution(&source).unwrap_err(), expected);
        }
    }
}

#[test]
fn property_names_as_a_schema_or_member_name_keeps_value_diagnostics() {
    let doc = format!("{PURE}\nmetadata: {{propertyNames: {{'e/o~': 1}}}}");
    for (rule, pointer) in [
        (
            json!({"properties": {"propertyNames": false}}),
            "/metadata/propertyNames",
        ),
        (
            json!({"patternProperties": {"propertyNames": false}}),
            "/metadata/propertyNames",
        ),
        (
            json!({"dependentSchemas": {"propertyNames": false}}),
            "/metadata",
        ),
        (json!({"$ref": "#/$defs/propertyNames"}), "/metadata"),
        (json!({"$ref": "#/$defs/obj/propertyNames"}), "/metadata"),
        (
            json!({"$dynamicRef": "#/$defs/obj/propertyNames"}),
            "/metadata",
        ),
    ] {
        let schemas = json!([{
            "$defs": {"propertyNames": false, "obj": {"propertyNames": false}},
            "properties": {"metadata": rule}
        }]);
        let profile = ValidationProfile::new(&schemas.to_string(), "{}").unwrap();
        let error = profile.validate_execution(&doc).unwrap_err();
        assert!(
            matches!(&error, ProfileError::Violation { instance_path, keyword, .. }
            if instance_path == pointer && keyword == "falseSchema"),
            "{error:?}"
        );
    }
}

#[test]
fn overlapping_profiles_keep_local_references_and_exact_numeric_bounds() {
    let lower: Value = serde_json::from_str(r#"{"minimum":1.0000000000000001}"#).unwrap();
    let upper: Value = serde_json::from_str(r#"{"maximum":1.0000000000000002}"#).unwrap();
    let constraint = |bound: &Value| {
        json!({
            "$defs":{"bound":bound},
            "properties":{"metadata":{"properties":{"amount":{"$ref":"#/$defs/bound"}}}}
        })
    };
    for bounds in [[&lower, &upper], [&upper, &lower]] {
        let schemas = json!([constraint(bounds[0]), constraint(bounds[1])]);
        let profile = ValidationProfile::new(&schemas.to_string(), "{}").unwrap();
        let editor = editor(&profile);
        let mut doc = workflow();
        for (number, valid) in [
            ("1.0000000000000000", false),
            ("1.0000000000000001", true),
            ("1.0000000000000002", true),
            ("1.00000000000000021", false),
            ("1.0000000000000003", false),
        ] {
            doc["metadata"] = json!({"amount":serde_json::from_str::<Value>(number).unwrap()});
            assert_eq!(editor.is_valid(&doc), valid, "{number}");
            assert_eq!(
                profile.validate_execution(&doc.to_string()).is_ok(),
                valid,
                "{number}"
            );
        }
    }
}

#[test]
fn independent_recursive_rules_keep_their_own_dynamic_scope_in_either_order() {
    let broad = json!({
        "$id":"urn:example:broad", "$dynamicAnchor":"node",
        "properties":{"metadata":{"$dynamicRef":"#node"}, "child":{"$dynamicRef":"#node"}}
    });
    let mut strict = broad.clone();
    strict["$id"] = json!("urn:example:strict");
    strict["properties"]["extra"] = json!(false);
    for rules in [json!([broad, strict]), json!([strict, broad])] {
        let profile = ValidationProfile::new(&rules.to_string(), "{}").unwrap();
        let exported = editor(&profile);
        let mut doc = workflow();
        for (child, valid) in [(json!({}), true), (json!({"extra":true}), false)] {
            doc["metadata"] = json!({"child":child});
            assert_eq!(profile.validate_execution(&doc.to_string()).is_ok(), valid);
            assert_eq!(exported.is_valid(&doc), valid);
        }
    }
}

#[test]
fn a_profile_preserves_grammar_and_execution_semantics() {
    let profile = ValidationProfile::new(
        r#"[{"properties":{"definition":{"properties":{"steps":{"items":{"properties":{"pluginOperation":true}}}}}}}]"#,
        "{}",
    ).unwrap();
    let editor = editor(&profile);
    let mut doc = workflow();
    doc["definition"]["steps"][0]["pluginOperation"] = json!("example");
    assert!(!editor.is_valid(&doc));
    assert!(matches!(
        profile.validate_execution(&doc.to_string()),
        Err(ProfileError::Definition(_))
    ));

    let mut doc = workflow();
    doc["definition"]["steps"][2]["needs"]["result"]["from"] = json!("missing");
    let source = doc.to_string();
    assert!(editor.is_valid(&doc));
    let core = validate_execution(&source).unwrap_err();
    assert!(
        matches!(profile.validate_execution(&source), Err(ProfileError::Definition(e)) if e==core)
    );
}

#[test]
fn invalid_schema_or_missing_offline_resource_fails_at_configuration() {
    for (schemas, resources, root) in [
        ("{}", "{}", "/schemas"),
        ("[true]", "[]", "/resources"),
        (
            r#"[{"properties":{"example":{"type":42}}}]"#,
            "{}",
            "/schemas/0",
        ),
        (
            "[]",
            r#"{"https://example.invalid/invalid":{"required":false}}"#,
            "/resources",
        ),
    ] {
        assert!(
            matches!(ValidationProfile::new(schemas, resources),
            Err(ProfileError::Configuration {ref path,..}) if path.starts_with(root)),
            "{schemas} {resources}"
        );
    }
    assert!(matches!(
        ValidationProfile::new(&format!("[{APPLICATION}]"), "{}"),
        Err(ProfileError::Configuration { .. })
    ));
}

#[test]
fn json_and_yaml_profile_sources_are_interchangeable() {
    let json_rules =
        r#"[{"properties":{"metadata":{"properties":{"amount":{"$ref":"urn:example:amount"}}}}}]"#;
    let json_resources = r##"{"urn:example:amount":{"$ref":"#/$defs/amount","$defs":{"amount":{"type":["number","null"],"maximum":1.0000000000000001}}}}"##;
    let yaml_rules = include_str!("../examples/validation-profile/amount-rules.yaml");
    let yaml_resources = include_str!("../examples/validation-profile/amount-resources.yaml");
    let baseline = ValidationProfile::new(json_rules, json_resources).unwrap();

    for rules in [json_rules, yaml_rules] {
        for resources in [json_resources, yaml_resources] {
            let profile = ValidationProfile::new(rules, resources).unwrap();
            assert_eq!(profile.authoring_schema(), baseline.authoring_schema());
            let editor = editor(&profile);
            for (amount, valid) in [
                ("null", true),
                ("1.0000000000000001", true),
                ("1.00000000000000011", false),
            ] {
                let mut doc = workflow();
                doc["metadata"] = json!({"amount": serde_json::from_str::<Value>(amount).unwrap()});
                let source = doc.to_string();
                let result = profile.validate_execution(&source);
                assert_eq!(result, baseline.validate_execution(&source));
                assert_eq!(result.is_ok(), valid, "{amount}");
                assert_eq!(editor.is_valid(&doc), valid, "{amount}");
                if !valid {
                    assert!(
                        matches!(result, Err(ProfileError::Violation { index: 0, instance_path, keyword, .. })
                        if instance_path == "/metadata/amount" && keyword == "maximum")
                    );
                }
            }
        }
    }
}

#[test]
fn yaml_profile_sources_enforce_document_limits_and_report_the_argument() {
    let too_deep = format!("- {}true{}", "[".repeat(33), "]".repeat(33));
    let too_many_nodes = "- true\n".repeat(8192);
    let too_large = format!("#{}\n{{}}", "x".repeat(256 * 1024));
    let too_large_with_bom = format!("\u{feff}[]{}", " ".repeat(256 * 1024 - 2));
    for (rules, resources, path, code) in [
        ("- \u{feff}required: [metadata]", "{}", "/schemas", "syntax"),
        ("\u{feff}\u{feff}- true", "{}", "/schemas", "syntax"),
        (&too_large_with_bom, "{}", "/schemas", "size"),
        ("- true\n---\n- false", "{}", "/schemas", "document_count"),
        ("- true\0\n- false", "{}", "/schemas", "syntax"),
        ("[]", "urn:x: true\0\nurn:y: false", "/resources", "syntax"),
        ("- title: \"a\u{1f}b\"", "{}", "/schemas", "syntax"),
        (
            "- &rule true\n- *rule",
            "{}",
            "/schemas",
            "unsupported_yaml",
        ),
        ("- !!bool true", "{}", "/schemas", "unsupported_yaml"),
        ("- <<: {}", "{}", "/schemas", "invalid_key"),
        ("- true: value", "{}", "/schemas", "non_string_key"),
        ("type: string", "{}", "/schemas", "array"),
        ("[]", "- true", "/resources", "object"),
        (
            "[]",
            "urn:x: true\nurn:x: false",
            "/resources",
            "invalid_key",
        ),
        ("- $ref: #/$defs/rule", "{}", "/schemas/0/$ref", "schema"),
        (&too_deep, "{}", "/schemas", "depth"),
        (&too_many_nodes, "{}", "/schemas", "size"),
        ("[]", &too_large, "/resources", "size"),
    ] {
        assert_eq!(
            ValidationProfile::new(rules, resources).unwrap_err(),
            ProfileError::Configuration {
                path: path.into(),
                code
            }
        );
    }
}

#[test]
fn one_leading_bom_is_ignored_in_authored_documents() {
    let required = "- $ref: 'urn:example:rule'";
    let catalog = "urn:example:rule: {required: [metadata]}";
    let baseline = ValidationProfile::new(required, catalog).unwrap();
    let profile = ValidationProfile::new(
        &format!("\u{feff}{required}"),
        &format!("\u{feff}{catalog}"),
    )
    .unwrap();
    assert_eq!(profile.authoring_schema(), baseline.authoring_schema());
    for definition in [PURE, WORKFLOW] {
        let with_bom = format!("\u{feff}{definition}");
        assert_eq!(
            validate_execution(&with_bom).unwrap(),
            validate_execution(definition).unwrap()
        );
        let err = baseline.validate_execution(definition).unwrap_err();
        assert!(matches!(&err, ProfileError::Violation { keyword, .. } if keyword == "required"));
        assert_eq!(profile.validate_execution(&with_bom).unwrap_err(), err);
    }
    let json = ValidationProfile::new("\u{feff}[true]", "\u{feff}{}").unwrap();
    assert_eq!(
        json.authoring_schema(),
        ValidationProfile::new("[true]", "{}")
            .unwrap()
            .authoring_schema()
    );
}

#[test]
fn nonprintable_yaml_characters_belong_in_quoted_scalars() {
    for ch in [
        '\u{7f}', '\u{81}', '\u{9f}', '\u{feff}', '\u{fffe}', '\u{ffff}',
    ] {
        let value = format!("a{ch}b");
        let json = json!([{"title": &value}]).to_string();
        let expected = ValidationProfile::new(&json, "{}").unwrap();
        for rules in [
            format!("- title: '{value}'"),
            format!("\u{feff}- title: '{value}'"),
            format!("- title: \"{value}\""),
            format!("- title: \"a\\u{:04X}b\"", ch as u32),
        ] {
            assert_eq!(
                ValidationProfile::new(&rules, "{}")
                    .unwrap()
                    .authoring_schema(),
                expected.authoring_schema()
            );
        }
        for rules in [
            format!("- title: {value}"),
            format!("- properties: {{{value}: true}}"),
            format!("- title: |\n    {value}"),
            format!("- title: >\n    {value}"),
            format!("- title: 'ok' # {value}"),
        ] {
            assert_eq!(
                ValidationProfile::new(&rules, "{}").unwrap_err(),
                ProfileError::Configuration {
                    path: "/schemas".into(),
                    code: "syntax"
                },
                "{rules:?}"
            );
        }
    }
}

#[test]
fn yaml_rules_accept_escaped_control_characters_in_strings() {
    let yaml = ValidationProfile::new(r#"- const: "a\0b""#, "{}").unwrap();
    let json = ValidationProfile::new(r#"[{"const":"a\u0000b"}]"#, "{}").unwrap();
    assert_eq!(yaml.authoring_schema(), json.authoring_schema());
}

#[test]
fn yaml_quoting_uses_the_parser_locations_for_comments_keys_and_multiline_text() {
    let ch = '\u{81}';
    for newline in ["\n", "\r", "\r\n"] {
        let rules = [
            "- description: |",
            "    a long Unicode line: 日本語",
            "  properties:",
            &format!("    'clé''{ch}':"),
            "      title: \"continued\\",
            &format!("        \\\"{ch}\" # ordinary comment"),
        ]
        .join(newline);
        assert!(ValidationProfile::new(&rules, "{}").is_ok(), "{rules:?}");
        for line in [
            format!("# 'raw{ch}'"),
            format!("- description: she's {ch}here"),
        ] {
            let invalid = format!("{rules}{newline}{line}");
            assert_eq!(
                ValidationProfile::new(&invalid, "{}").unwrap_err(),
                ProfileError::Configuration {
                    path: "/schemas".into(),
                    code: "syntax"
                }
            );
        }
    }
    let resources = format!("urn:example:text: {{title: a{ch}b}}");
    assert_eq!(
        ValidationProfile::new("[]", &resources).unwrap_err(),
        ProfileError::Configuration {
            path: "/resources".into(),
            code: "syntax"
        }
    );
    let definition = format!("{PURE}\nmetadata: a{ch}b");
    assert_eq!(
        validate_execution(&definition).unwrap_err().to_string(),
        "definition:syntax"
    );
    assert!(ValidationProfile::new("- title: a\u{85}b", "{}").is_ok());
}

#[test]
fn resource_identities_do_not_depend_on_the_profile_array_order() {
    let shared = json!({
        "$id": "https://schemas.example.invalid/shared",
        "$defs": {"label": {"$anchor":"label","type":"string","minLength":2}}
    });
    let consumer = json!({
        "$id":"https://schemas.example.invalid/check",
        "properties":{"metadata":{"properties":{"label":{"$ref":"shared#label"}}}}
    });
    for ordered in [json!([shared, consumer]), json!([consumer, shared])] {
        let profile = ValidationProfile::new(&ordered.to_string(), "{}").unwrap();
        let editor = editor(&profile);
        let mut doc = workflow();
        for (label, valid) in [("ok", true), ("x", false)] {
            doc["metadata"] = json!({"label":label});
            assert_eq!(profile.validate_execution(&doc.to_string()).is_ok(), valid);
            assert_eq!(editor.is_valid(&doc), valid);
        }
    }
    let duplicate = json!([shared, shared]);
    assert!(matches!(
        ValidationProfile::new(&duplicate.to_string(), "{}"),
        Err(ProfileError::Configuration { .. })
    ));
}

#[test]
fn editor_export_preserves_root_references_and_authored_data_in_nested_resources() {
    let annotation = json!({"$id":"urn:test:sample", "$ref":"#/examples/0"});
    let profile = json!({
        "$id":"urn:test:outer",
        "$ref":"#/$defs/inner",
        "$defs":{"inner":{
            "$id":"urn:test:inner",
            "$ref":"#/$defs/leaf",
            "$defs":{"leaf":{
                "$id":"urn:test:leaf",
                "$ref":"#/$defs/object",
                "$defs":{"object":{"type":"object"}},
                "allOf":[{"required":["definition"]}]
            }}
        }},
        "examples":[annotation]
    });
    let profile = ValidationProfile::new(&json!([profile]).to_string(), "{}").unwrap();
    let bundle: Value = serde_json::from_str(profile.authoring_schema()).unwrap();
    let outer = bundle["$defs"]
        .as_object()
        .unwrap()
        .values()
        .find(|value| value["$id"] == "urn:test:outer")
        .unwrap();
    assert_eq!(outer["allOf"], json!([true]));
    assert_eq!(outer["$ref"], "#/$defs/inner");
    assert_eq!(outer["examples"][0], annotation);
    let inner = &outer["$defs"]["inner"];
    assert_eq!(inner["allOf"], json!([true]));
    assert_eq!(
        inner["$defs"]["leaf"]["allOf"],
        json!([{"required":["definition"]}])
    );
    let check = editor(&profile);
    for (doc, expected) in [
        (workflow(), true),
        (json!({"dsl":"choral/flows-v1-beta.2","schemas":{}}), false),
    ] {
        assert_eq!(check.is_valid(&doc), expected);
    }
}
