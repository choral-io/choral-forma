//! Host-selected, whole-document JSON Schema validation.
mod bundle;
mod references;

use std::fmt;

use jsonschema::{Validator, error::ValidationErrorKind};
use serde_json::Value;

use self::references::{Children, children};
use crate::{
    DefinitionError, ErrorStage, definition_preview, execution::inventory, parse_document,
    values::parse_json_or_yaml,
};

/// An error from building a profile or admitting a Definition. Locations use JSON Pointer syntax.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProfileError {
    /// The core parser, grammar or execution checks rejected the document.
    Definition(DefinitionError),
    /// Invalid profile input. The pointer begins with `/schemas` or `/resources`.
    Configuration { path: String, code: &'static str },
    /// The first failing profile Schema, in the order supplied by the host.
    Violation {
        /// Zero-based index in the host's Schema array.
        index: usize,
        /// Location in the Definition, including the name of a missing required property.
        instance_path: String,
        /// JSON Pointer to the failed assertion in its Schema resource.
        schema_path: String,
        /// Absolute keyword location when the validator supplies a resource URI.
        schema_location: Option<String>,
        /// The JSON Schema keyword that failed.
        keyword: String,
    },
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Definition(error) => error.fmt(f),
            Self::Configuration { path, code } => write!(f, "profile:{code} at {path}"),
            Self::Violation {
                index,
                instance_path,
                schema_path,
                schema_location,
                keyword,
            } => {
                write!(
                    f,
                    "profile:violation at {instance_path:?}: schema {index} failed {keyword} at "
                )?;
                write!(f, "{:?}", schema_location.as_deref().unwrap_or(schema_path))
            }
        }
    }
}

impl std::error::Error for ProfileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Definition(error) => Some(error),
            _ => None,
        }
    }
}

fn configuration(path: impl Into<String>, code: &'static str) -> ProfileError {
    ProfileError::Configuration {
        path: path.into(),
        code,
    }
}

// A reference to a false Schema can end at the same schema_path as the
// propertyNames applicator. The evaluation path records how it was applied.
fn applied_property_names(path: &str) -> bool {
    let Some(parent) = path.strip_suffix("/propertyNames") else {
        return false;
    };
    let mut tokens = parent.split('/').skip(1);
    while let Some(keyword) = tokens.next() {
        // A map key or array index selects a subschema; it is not a keyword.
        if matches!(children(keyword), Children::Map | Children::List) && tokens.next().is_none() {
            return false;
        }
    }
    true
}

/// An offline set of Draft 2020-12 Schemas applied to the complete Definition document.
///
/// Every supplied Schema must accept the document in addition to the core grammar
/// and the semantic checks of the selected operation. An empty array uses the core rules alone.
pub struct ValidationProfile {
    authoring_schema: String,
    validators: Vec<Validator>,
}

impl fmt::Debug for ValidationProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValidationProfile")
            .field("schema_count", &self.validators.len())
            .finish_non_exhaustive()
    }
}

impl ValidationProfile {
    /// Compile an ordered array of complete Schemas and an offline map of resources
    /// keyed by absolute URI. Each argument accepts JSON or one JSON-compatible YAML
    /// document, independently. Pass `[]` and `{}` for an unconstrained host profile.
    pub fn new(schemas_source: &str, resources_source: &str) -> Result<Self, ProfileError> {
        let schemas = parse_json_or_yaml(schemas_source, ErrorStage::Input)
            .map_err(|error| configuration("/schemas", error.code()))?;
        let schemas = schemas
            .as_array()
            .ok_or_else(|| configuration("/schemas", "array"))?;
        let resources = parse_json_or_yaml(resources_source, ErrorStage::Input)
            .map_err(|error| configuration("/resources", error.code()))?;
        let resources = resources
            .as_object()
            .ok_or_else(|| configuration("/resources", "object"))?;
        let (authoring_schema, validators) = bundle::build(schemas, resources)?;
        Ok(Self {
            authoring_schema,
            validators,
        })
    }

    /// Export the core grammar, profile Schemas and their offline resources in one
    /// Draft 2020-12 document for editors and other Schema validators.
    pub fn authoring_schema(&self) -> &str {
        &self.authoring_schema
    }

    /// Apply the profile and return the same preview as [`crate::validate_definition`].
    pub fn validate_definition(&self, source: &str) -> Result<String, ProfileError> {
        self.validate(source, definition_preview)
    }

    /// Apply the profile and return the same executable inventory as [`crate::validate_execution`].
    pub fn validate_execution(&self, source: &str) -> Result<String, ProfileError> {
        self.validate(source, inventory)
    }

    fn validate(
        &self,
        source: &str,
        core: fn(&Value) -> Result<String, DefinitionError>,
    ) -> Result<String, ProfileError> {
        let document = parse_document(source).map_err(ProfileError::Definition)?;
        let result = core(&document).map_err(ProfileError::Definition)?;
        for (index, validator) in self.validators.iter().enumerate() {
            if let Err(error) = validator.validate(&document) {
                let mut keyword = error.kind().keyword();
                let property = match error.kind() {
                    ValidationErrorKind::Required { property } => {
                        // The validator uses one error kind for required and dependentRequired.
                        if let Some((_, requirement)) =
                            error.schema_path().as_str().rsplit_once('/')
                        {
                            keyword = requirement;
                        }
                        property.as_str()
                    }
                    ValidationErrorKind::AdditionalProperties { unexpected }
                    | ValidationErrorKind::UnevaluatedProperties { unexpected } => {
                        unexpected.first().map(String::as_str)
                    }
                    ValidationErrorKind::PropertyNames { error } => error.instance().as_str(),
                    // The boolean fast path reports the entire nonempty object.
                    ValidationErrorKind::FalseSchema
                        if applied_property_names(error.evaluation_path().as_str()) =>
                    {
                        keyword = "propertyNames";
                        error
                            .instance()
                            .as_object()
                            .and_then(|obj| obj.keys().next())
                            .map(String::as_str)
                    }
                    _ => None,
                };
                let instance_path = error.instance_path();
                return Err(ProfileError::Violation {
                    index,
                    instance_path: match property {
                        Some(name) => instance_path.join(name).to_string(),
                        None => instance_path.to_string(),
                    },
                    schema_path: error.schema_path().to_string(),
                    schema_location: error.absolute_keyword_location().map(ToString::to_string),
                    keyword: keyword.into(),
                });
            }
        }
        Ok(result)
    }
}
