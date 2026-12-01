use flows_dsl::{
    ProfileError, ValidationProfile, execution_topology, replay_execution, validate_execution,
};
use serde_json::{Value, json};

const SOURCE: &str = include_str!("../examples/input-contracts.json");
const LOCATIONS: [&str; 4] = [
    "",
    "/definition",
    "/definition/steps/0",
    "/definition/steps/1/watch/observe/submission",
];

#[test]
fn profiles_read_exact_metadata_at_each_location_without_changing_execution() {
    let unknown: Value = serde_json::from_str(
        r#"{"other.editor":{"$ref":"missing#","$expr":[2,1],"n":1.0000000000000001}}"#,
    )
    .unwrap();
    let replay = |source: &str| {
        replay_execution(
            source,
            "r",
            "i",
            r#"{"amount":2}"#,
            r#"{"version":1,"facts":[]}"#,
        )
        .unwrap()
    };
    for value in [
        Value::Null,
        json!(false),
        json!(3),
        json!("note"),
        json!([2, 1]),
        unknown,
    ] {
        let mut doc: Value = serde_json::from_str(SOURCE).unwrap();
        for location in LOCATIONS {
            doc.pointer_mut(location).unwrap()["metadata"] = value.clone();
        }
        doc["definition"]["title"] = json!("Edited title");
        let edited = doc.to_string();
        let at_scope = json!({"required":["metadata"], "properties":{"metadata":{"const":value}}});
        let mut definition = at_scope.clone();
        definition["properties"]["steps"] = json!({"prefixItems": [
            at_scope,
            {"properties":{"watch":{"properties":{"observe":{"properties":{"submission":at_scope}}}}}}
        ]});
        let mut rule = at_scope;
        rule["properties"]["definition"] = definition;
        let profile = ValidationProfile::new(&json!([rule]).to_string(), "{}").unwrap();
        assert_eq!(
            profile.validate_execution(&edited).unwrap(),
            validate_execution(SOURCE).unwrap()
        );
        for location in LOCATIONS {
            let mut changed = doc.clone();
            let scope = changed.pointer_mut(location).unwrap();
            let keyword = if value.is_object() {
                // These decimals round to the same f64. The profile must distinguish them.
                scope["metadata"]["other.editor"]["n"] =
                    serde_json::from_str("1.00000000000000011").unwrap();
                "const"
            } else {
                scope.as_object_mut().unwrap().remove("metadata");
                "required"
            };
            assert!(matches!(profile.validate_execution(&changed.to_string()),
                Err(ProfileError::Violation {instance_path, keyword: actual, ..})
                    if instance_path == format!("{location}/metadata") && actual == keyword));
        }
        assert_eq!(
            execution_topology(&edited).unwrap(),
            execution_topology(SOURCE).unwrap()
        );
        assert_eq!(replay(&edited), replay(SOURCE));
    }
}
