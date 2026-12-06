use mido_protocol::{JsonObject, JsonValue, ToolDefinition, ToolExecutionPolicy};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolPolicyDecision {
    Allow,
    Deny {
        code: String,
        reason: String,
    },
    RequireConfirmation {
        level: ConfirmationLevel,
        code: Option<String>,
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmationLevel {
    User,
    Strong,
}

#[derive(Clone, Debug)]
pub struct ToolPolicyContext {
    pub action: ToolPolicyAction,
    pub run_id: String,
    pub thread_id: Option<String>,
    pub tool: ToolDefinition,
    pub args: Option<JsonObject>,
    pub state: JsonObject,
    pub metadata: Option<JsonObject>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolPolicyAction {
    Expose,
    Execute,
    Resume,
}

pub type ToolPolicyProvider =
    std::sync::Arc<dyn Fn(ToolPolicyContext) -> ToolPolicyDecision + Send + Sync>;

#[derive(Clone, Debug)]
pub enum DefaultToolPolicyMode {
    Permissive,
    Balanced,
    Strict,
}

pub fn default_tool_policy(mode: DefaultToolPolicyMode) -> ToolPolicyProvider {
    std::sync::Arc::new(move |context| {
        if matches!(mode, DefaultToolPolicyMode::Permissive) {
            return ToolPolicyDecision::Allow;
        }
        let Some(policy) = policy_metadata(&context.tool) else {
            return if matches!(mode, DefaultToolPolicyMode::Strict) {
                ToolPolicyDecision::Deny {
                    code: "tool_policy_missing".into(),
                    reason: format!("Tool \"{}\" is missing policy metadata", context.tool.name),
                }
            } else {
                ToolPolicyDecision::Allow
            };
        };
        if matches!(
            context.tool.execution_policy,
            ToolExecutionPolicy::ClientInteractive
        ) {
            return ToolPolicyDecision::Allow;
        }
        if is_destructive(&policy) {
            return ToolPolicyDecision::Deny {
                code: "tool_policy_denied".into(),
                reason: format!(
                    "Tool \"{}\" requires an interactive confirmation policy",
                    context.tool.name
                ),
            };
        }
        if matches!(mode, DefaultToolPolicyMode::Strict) && is_medium_risk(&policy) {
            return ToolPolicyDecision::Deny {
                code: "tool_policy_denied".into(),
                reason: format!("Tool \"{}\" is not low risk", context.tool.name),
            };
        }
        ToolPolicyDecision::Allow
    })
}

fn policy_metadata(tool: &ToolDefinition) -> Option<JsonObject> {
    tool.metadata.as_ref()?.get("policy")?.as_object().cloned()
}
fn policy_risk(policy: &JsonObject) -> Option<&str> {
    policy.get("risk").and_then(JsonValue::as_str)
}
fn policy_effects(policy: &JsonObject) -> Vec<&str> {
    policy
        .get("effects")
        .and_then(JsonValue::as_array)
        .map(|values| values.iter().filter_map(JsonValue::as_str).collect())
        .unwrap_or_default()
}
fn is_destructive(policy: &JsonObject) -> bool {
    matches!(policy_risk(policy), Some("high" | "destructive"))
        || policy_effects(policy).iter().any(|effect| {
            matches!(
                *effect,
                "delete" | "export" | "send" | "pay" | "permission" | "config"
            )
        })
}
fn is_medium_risk(policy: &JsonObject) -> bool {
    matches!(policy_risk(policy), Some("medium" | "high" | "destructive"))
        || policy_effects(policy)
            .iter()
            .any(|effect| *effect != "read")
}
