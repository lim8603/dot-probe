//! Job templates — the step sequence a `JobTemplate` order expands into.
//!
//! An order carries *what the upstream wants* (`OrderIntent::JobTemplate`); the
//! steps live in a template the fleet was handed at `InitFleet`, alongside the
//! robot roster (see `probe_host_interface::OrderIntent::JobTemplate`). This
//! module holds those templates and expands one — substituting the order's
//! bindings into each step's `{placeholder}` target — into the steps the planner
//! runs. A template may also say which payload type its orders carry; the order
//! then goes the way of a transport of that type. See ADR-086.
//!
//! The registry is master data **delivered, not authored here**: a template's
//! CRUD lives in Solution (the `job_templates` table). The fleet reads it the
//! same way it reads the robot roster — a `JobTemplate` order for a template
//! the fleet was never handed is refused, not silently planned as nothing.
//!
//! Steps are [`HostOrderStep`] because expansion feeds the boundary: the
//! expanded sequence takes the exact path an upstream's dictated steps do, so
//! no per-kind branch survives past intake.

use std::collections::{BTreeMap, HashMap};

use probe_host_interface::HostOrderStep;

/// A job template — an ordered step sequence whose targets may hold
/// `{placeholder}` tokens the order fills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobTemplate {
    steps: Vec<HostOrderStep>,
    /// The payload type its orders carry; `None` = the template says none.
    payload_type: Option<String>,
}

impl JobTemplate {
    /// A template from its ordered steps, saying no payload type.
    #[must_use]
    pub fn new(steps: Vec<HostOrderStep>) -> Self {
        Self {
            steps,
            payload_type: None,
        }
    }

    /// Say which payload type its orders carry; `None` or an empty one says none.
    #[must_use]
    pub fn with_payload_type(mut self, payload_type: Option<String>) -> Self {
        self.payload_type = payload_type.filter(|name| !name.is_empty());
        self
    }
}

/// Why a job template could not be expanded into steps.
///
/// Two distinct faults, not one: the upstream's fix differs — register the
/// template vs supply the missing value — so each maps to its own
/// `RejectionReason`, keeping the refusal count honest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateError {
    /// No template with this id is held.
    Unknown,
    /// A `{name}` placeholder in a step had no value in the order's bindings.
    Unbound {
        /// The placeholder that went unfilled.
        placeholder: String,
    },
}

/// The job templates a fleet holds, keyed by id — delivered at `InitFleet` and
/// again by `SyncFleet` whenever master data changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TemplateRegistry {
    templates: HashMap<String, JobTemplate>,
}

impl TemplateRegistry {
    /// An empty registry. A fleet handed no templates refuses every
    /// `JobTemplate` order with [`TemplateError::Unknown`] — the honest answer,
    /// since it holds none.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from `(template_id, template)` pairs. A repeated id keeps the last,
    /// matching `HashMap` — the delivery is a whole snapshot, not a merge.
    pub fn from_templates<I>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (String, JobTemplate)>,
    {
        Self {
            templates: pairs.into_iter().collect(),
        }
    }

    /// Number of templates held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.templates.len()
    }

    /// Whether no template is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    /// The payload type orders from `template_id` carry, if it is held and says one.
    #[must_use]
    pub fn payload_type(&self, template_id: &str) -> Option<&str> {
        self.templates.get(template_id)?.payload_type.as_deref()
    }

    /// Expand `template_id` into concrete steps, filling each `{placeholder}`
    /// from `bindings`.
    ///
    /// # Errors
    /// [`TemplateError::Unknown`] if no such template is held;
    /// [`TemplateError::Unbound`] if a step names a placeholder `bindings` does
    /// not supply.
    pub fn expand(
        &self,
        template_id: &str,
        bindings: &BTreeMap<String, String>,
    ) -> Result<Vec<HostOrderStep>, TemplateError> {
        let template = self
            .templates
            .get(template_id)
            .ok_or(TemplateError::Unknown)?;
        template
            .steps
            .iter()
            .map(|step| {
                Ok(HostOrderStep::new(
                    step.kind,
                    substitute(&step.target, bindings)?,
                ))
            })
            .collect()
    }
}

/// Replace every `{name}` in `raw` with `bindings["name"]`.
///
/// A literal id (no braces) passes through untouched, so a template naming a
/// concrete node keeps working. Text around a placeholder is kept verbatim:
/// `"{station}-in"` with `station=STK-01` becomes `"STK-01-in"`.
///
/// # Errors
/// [`TemplateError::Unbound`] the first time a `{name}` has no binding — an
/// unfilled placeholder must stop the order here, not reach routing as a literal
/// `{name}` node that does not exist (which would misreport as a routing fault).
fn substitute(raw: &str, bindings: &BTreeMap<String, String>) -> Result<String, TemplateError> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    loop {
        let Some(open) = rest.find('{') else {
            out.push_str(rest);
            return Ok(out);
        };
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            // An unmatched '{' is not a placeholder — keep the rest verbatim.
            out.push('{');
            out.push_str(after);
            return Ok(out);
        };
        let name = &after[..close];
        let value = bindings.get(name).ok_or_else(|| TemplateError::Unbound {
            placeholder: name.to_owned(),
        })?;
        out.push_str(value);
        rest = &after[close + 1..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_host_interface::HostStepKind;

    fn bindings(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn course() -> JobTemplate {
        JobTemplate::new(vec![
            HostOrderStep::new(HostStepKind::Move, "{station}"),
            HostOrderStep::new(HostStepKind::WorkInstruction, "{station}"),
            HostOrderStep::new(HostStepKind::Move, "N-DOCK"),
        ])
    }

    /// The whole point: the same course, run "at STK-01 today".
    #[test]
    fn a_template_expands_with_its_bindings() {
        let registry = TemplateRegistry::from_templates([("JT-01".to_owned(), course())]);
        let steps = registry
            .expand("JT-01", &bindings(&[("station", "STK-01")]))
            .expect("expand");
        assert_eq!(
            steps,
            vec![
                HostOrderStep::new(HostStepKind::Move, "STK-01"),
                HostOrderStep::new(HostStepKind::WorkInstruction, "STK-01"),
                HostOrderStep::new(HostStepKind::Move, "N-DOCK"),
            ]
        );
    }

    /// A template the fleet was never handed is refused as `Unknown`, not
    /// planned as an empty sequence.
    #[test]
    fn an_unheld_template_is_unknown() {
        let registry = TemplateRegistry::from_templates([("JT-01".to_owned(), course())]);
        assert_eq!(
            registry.expand("JT-99", &BTreeMap::new()),
            Err(TemplateError::Unknown)
        );
    }

    /// The empty registry (a fleet handed none) refuses everything as `Unknown`.
    #[test]
    fn the_empty_registry_holds_nothing() {
        let registry = TemplateRegistry::new();
        assert!(registry.is_empty());
        assert_eq!(
            registry.expand("JT-01", &BTreeMap::new()),
            Err(TemplateError::Unknown)
        );
    }

    /// A placeholder the order did not fill names itself in the error — the
    /// operator's fix is to supply *that* binding.
    #[test]
    fn a_missing_binding_names_the_placeholder() {
        let registry = TemplateRegistry::from_templates([("JT-01".to_owned(), course())]);
        assert_eq!(
            registry.expand("JT-01", &bindings(&[("wrong", "X")])),
            Err(TemplateError::Unbound {
                placeholder: "station".to_owned(),
            })
        );
    }

    /// A binding substitutes only its own token; surrounding text is verbatim,
    /// so a template may compose an id from a placeholder and a literal suffix.
    #[test]
    fn substitution_keeps_the_text_around_the_placeholder() {
        assert_eq!(
            substitute("{station}-in", &bindings(&[("station", "STK-01")])).unwrap(),
            "STK-01-in"
        );
        assert_eq!(
            substitute("N-DOCK", &bindings(&[])).unwrap(),
            "N-DOCK",
            "a literal id passes through"
        );
    }

    /// Two placeholders in one target both resolve.
    #[test]
    fn multiple_placeholders_all_resolve() {
        assert_eq!(
            substitute("{a}-{b}", &bindings(&[("a", "1"), ("b", "2")])).unwrap(),
            "1-2"
        );
    }
}
