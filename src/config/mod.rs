use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::FlowError;
use crate::runners::PhaseKind;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub state: StateConfig,
    pub providers: HashMap<String, ProviderConfig>,
    pub profiles: HashMap<String, ProfileConfig>,
    pub workflows: HashMap<String, WorkflowConfig>,
    pub hooks: HooksConfig,
}

impl Default for Config {
    fn default() -> Self {
        let mut providers = HashMap::new();
        providers.insert("local".to_string(), ProviderConfig::default_local());

        let mut profiles = HashMap::new();
        profiles.insert("local-fast".to_string(), ProfileConfig::default());
        profiles.insert(
            "agy".to_string(),
            ProfileConfig {
                runner: Some("agy".to_string()),
                plan_runner: "agy".to_string(),
                step_runner: "agy".to_string(),
                triage_runner: "agy".to_string(),
                handoff_runner: "agy".to_string(),
                complete_runner: "native:local".to_string(),
                max_skills_per_step: 6,
                max_files_per_step: 10,
                max_prompt_tokens: Some(100_000),
                max_chars_per_file: Some(40_000),
                step_thinking: "minimal".to_string(),
                ..ProfileConfig::default()
            },
        );

        let mut workflows = HashMap::new();
        workflows.insert("local".to_string(), WorkflowConfig::default());
        workflows.insert(
            "hybrid".to_string(),
            WorkflowConfig {
                plan: "agy".to_string(),
                step: "local-fast".to_string(),
                triage: "local-fast".to_string(),
                handoff: "local-fast".to_string(),
                complete: "local-fast".to_string(),
            },
        );
        workflows.insert(
            "agy".to_string(),
            WorkflowConfig {
                plan: "agy".to_string(),
                step: "agy".to_string(),
                triage: "agy".to_string(),
                handoff: "agy".to_string(),
                complete: "local-fast".to_string(),
            },
        );

        Self {
            state: StateConfig::default(),
            providers,
            profiles,
            workflows,
            hooks: HooksConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct StateConfig {
    pub db_path: String,
}

impl Default for StateConfig {
    fn default() -> Self {
        Self {
            db_path: "~/.local/state/flow/runs.db".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ProviderConfig {
    #[serde(rename = "type")]
    pub kind: String,
    pub base_url: String,
    pub model: String,
    pub api_key_env: Option<String>,
    pub context_window: usize,
    pub max_prompt_tokens: usize,
    pub temperature: f32,
    pub top_p: f32,
    pub max_tokens: usize,
    pub reasoning_effort: String,
    pub timeout_sec: u64,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self::default_local()
    }
}

impl ProviderConfig {
    pub fn default_local() -> Self {
        Self {
            kind: "openai-compat".to_string(),
            base_url: "http://localhost:8000/v1".to_string(),
            model: "local-model".to_string(),
            api_key_env: Some("OPENAI_API_KEY".to_string()),
            context_window: 131_072,
            max_prompt_tokens: 28_000,
            temperature: 0.6,
            top_p: 0.9,
            max_tokens: 2048,
            reasoning_effort: "low".to_string(),
            timeout_sec: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct WorkflowConfig {
    pub plan: String,
    pub step: String,
    pub triage: String,
    pub handoff: String,
    pub complete: String,
}

impl Default for WorkflowConfig {
    fn default() -> Self {
        Self {
            plan: "local-fast".to_string(),
            step: "local-fast".to_string(),
            triage: "local-fast".to_string(),
            handoff: "local-fast".to_string(),
            complete: "local-fast".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ProfileConfig {
    pub runner: Option<String>,
    pub plan_runner: String,
    pub step_runner: String,
    pub triage_runner: String,
    pub handoff_runner: String,
    pub complete_runner: String,
    pub max_skills_per_step: usize,
    pub max_files_per_step: usize,
    pub max_steps: usize,
    pub max_prompt_tokens: Option<usize>,
    pub max_chars_per_file: Option<usize>,
    /// Model context window in tokens. When set, prompt tokens, files per step and
    /// characters per file are derived from it (see `context::budget`) unless
    /// explicitly configured.
    pub context_window: Option<usize>,
    pub model: Option<String>,
    pub step_thinking: String,
}

/// Default `max_files_per_step`; a profile left at this value adopts the derived budget.
pub const DEFAULT_MAX_FILES_PER_STEP: usize = 3;

impl ProfileConfig {
    pub fn runner_for_phase<'a>(&'a self, legacy_phase_runner: &'a str) -> &'a str {
        self.runner.as_deref().unwrap_or(legacy_phase_runner)
    }

    /// Unified per-phase runner spec resolution: the single `runner` field wins
    /// when set, otherwise the legacy per-phase field applies (temporary shim).
    pub fn phase_runner_spec(&self, phase: PhaseKind) -> &str {
        let legacy = match phase {
            PhaseKind::Plan => &self.plan_runner,
            PhaseKind::Step => &self.step_runner,
            PhaseKind::Triage => &self.triage_runner,
            PhaseKind::Handoff => &self.handoff_runner,
            PhaseKind::Complete => &self.complete_runner,
        };
        self.runner.as_deref().unwrap_or(legacy)
    }

    /// True when the profile relies on the legacy per-phase `*_runner` fields,
    /// i.e. no unified `runner` is set and at least one phase runner differs
    /// from its default. Used to detect configs that need migration.
    pub fn has_legacy_phase_runners(&self) -> bool {
        if self.runner.is_some() {
            return false;
        }
        let defaults = ProfileConfig::default();
        self.plan_runner != defaults.plan_runner
            || self.step_runner != defaults.step_runner
            || self.triage_runner != defaults.triage_runner
            || self.handoff_runner != defaults.handoff_runner
            || self.complete_runner != defaults.complete_runner
    }
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            runner: None,
            plan_runner: "pi-dev".to_string(),
            step_runner: "pi-dev".to_string(),
            triage_runner: "native:local".to_string(),
            handoff_runner: "native:local".to_string(),
            complete_runner: "native:local".to_string(),
            max_skills_per_step: 3,
            max_files_per_step: DEFAULT_MAX_FILES_PER_STEP,
            max_steps: 10,
            max_prompt_tokens: None,
            max_chars_per_file: None,
            context_window: None,
            model: None,
            step_thinking: "minimal".to_string(),
        }
    }
}

/// Execution mode of a hook: `observe` logs only, `enforce` blocks on non-zero exit.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum HookMode {
    #[default]
    Observe,
    Enforce,
}

/// Configuration for a single declarative shell hook.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct HookConfig {
    /// Shell command executed for the hook.
    pub command: String,
    /// Whether failures block (`enforce`) or only log (`observe`).
    pub mode: HookMode,
    /// Execution timeout in seconds (0 = no timeout).
    pub timeout_sec: u64,
    /// Maximum number of output bytes captured from the hook.
    pub max_output_bytes: usize,
    /// If true, hook failures do not block the workflow (fail-open).
    pub fail_open: bool,
}

impl Default for HookConfig {
    fn default() -> Self {
        Self {
            command: String::new(),
            mode: HookMode::default(),
            timeout_sec: 30,
            max_output_bytes: 64 * 1024,
            fail_open: true,
        }
    }
}

impl HookConfig {
    /// A hook is considered configured when it declares a non-empty command.
    pub fn is_configured(&self) -> bool {
        !self.command.trim().is_empty()
    }
}

/// The four declarative hooks. Unconfigured hooks (empty command) stay silent.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct HooksConfig {
    pub pre_exec: HookConfig,
    pub post_plan: HookConfig,
    pub pre_complete: HookConfig,
    pub memory_cmd: HookConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectConfig {
    pub project: Option<String>,
    pub workflow: Option<String>,
    pub profile: Option<String>,
    pub pinned_skills: Vec<String>,
    /// Optional per-step turn cap (default: 25 when omitted).
    pub max_turns_per_step: Option<usize>,
    /// Plan Gate mode for decomposition warnings: "warn" (default) or "block".
    pub plan_gate_mode: Option<String>,
    pub verify: VerifyConfig,
    pub git: GitConfig,
    pub deploy: DeployConfig,
    pub complete: CompleteConfig,
    pub context: ContextConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ContextConfig {
    pub file: String,
    pub adr_dir: String,
    pub adr_template: Option<String>,
    pub max_lines: usize,
    pub max_tokens: usize,
    pub max_rule_tokens: usize,
    pub rules: BTreeMap<String, String>,
}

impl Default for ContextConfig {
    fn default() -> Self {
        Self {
            file: "CONTEXT.md".to_string(),
            adr_dir: "docs/adr".to_string(),
            adr_template: None,
            max_lines: 100,
            max_tokens: 2000,
            max_rule_tokens: 400,
            rules: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VerifyConfig {
    pub gate: Option<String>,
    /// Optional diagnostic extractor preset: "auto" (default), "generic", "cargo", "ts", "python", or "java".
    pub error_profile: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct GitConfig {
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub auto_branch: bool,
    pub branch_prefix: String,
    pub auto_commit_step: bool,
    pub step_no_verify: bool,
    pub merge_strategy: String,
}

impl Default for GitConfig {
    fn default() -> Self {
        Self {
            remote: None,
            branch: None,
            auto_branch: true,
            branch_prefix: "flow/".to_string(),
            auto_commit_step: true,
            step_no_verify: true,
            merge_strategy: "no-ff".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct CompleteConfig {
    pub steps: Vec<String>,
}

impl Default for CompleteConfig {
    fn default() -> Self {
        Self {
            steps: vec![
                "verify".to_string(),
                "archive".to_string(),
                "commit".to_string(),
                "merge".to_string(),
                "push".to_string(),
                "deploy".to_string(),
                "health".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DeployConfig {
    pub cmd: Option<String>,
    pub health_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedConfig {
    pub global: Config,
    pub project: ProjectConfig,
    pub active_workflow_name: Option<String>,
    pub active_workflow: Option<WorkflowConfig>,
    pub active_profile_name: String,
    pub active_profile: ProfileConfig,
    pub project_name: String,
}

pub fn expand_tilde(input: &str) -> PathBuf {
    if let Some(rest) = input.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(input)
}

pub fn global_config_root() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    dirs::home_dir().map(|h| h.join(".config"))
}

pub fn default_global_config_path() -> Option<PathBuf> {
    for var in ["FLOW_CONFIG", "PI_FLOW_CONFIG"] {
        if let Ok(p) = std::env::var(var) {
            if !p.trim().is_empty() {
                return Some(PathBuf::from(p));
            }
        }
    }
    global_config_root().map(|d| {
        let primary = d.join("flow").join("config.toml");
        if primary.is_file() {
            return primary;
        }
        let legacy = d.join("pi-flow").join("config.toml");
        if legacy.is_file() {
            legacy
        } else {
            primary
        }
    })
}

pub fn load_resolved_config(
    global_path: Option<&Path>,
    repo_dir: &Path,
) -> Result<ResolvedConfig, FlowError> {
    let global = match global_path {
        Some(p) if p.is_file() => {
            let raw = fs::read_to_string(p)?;
            toml::from_str::<Config>(&raw)
                .map_err(|e| FlowError::Config(format!("invalid {}: {e}", p.display())))?
        }
        _ => Config::default(),
    };

    let primary_proj = repo_dir.join(".flow.toml");
    let legacy_proj = repo_dir.join(".pi-flow.toml");
    let project_file = if primary_proj.is_file() {
        Some(primary_proj)
    } else if legacy_proj.is_file() {
        Some(legacy_proj)
    } else {
        None
    };

    let project = if let Some(pf) = project_file {
        let raw = fs::read_to_string(&pf)?;
        toml::from_str::<ProjectConfig>(&raw)
            .map_err(|e| FlowError::Config(format!("invalid {}: {e}", pf.display())))?
    } else {
        ProjectConfig::default()
    };

    let active_workflow_name = project.workflow.clone().or_else(|| {
        if project.profile.is_none() && global.workflows.contains_key("local") {
            Some("local".to_string())
        } else {
            None
        }
    });

    let active_workflow =
        match &active_workflow_name {
            Some(wf_name) => Some(global.workflows.get(wf_name).cloned().ok_or_else(|| {
                FlowError::Config(format!("unknown workflow '{wf_name}' in config"))
            })?),
            None => None,
        };

    let active_profile_name = active_workflow
        .as_ref()
        .map(|wf| wf.step.clone())
        .or_else(|| project.profile.clone())
        .unwrap_or_else(|| "local-fast".to_string());

    let active_profile = global
        .profiles
        .get(&active_profile_name)
        .cloned()
        .ok_or_else(|| {
            FlowError::Config(format!("unknown profile '{active_profile_name}' in config"))
        })?;

    let project_name = project
        .project
        .clone()
        .or_else(|| {
            repo_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
        })
        .unwrap_or_else(|| "project".to_string());

    Ok(ResolvedConfig {
        global,
        project,
        active_workflow_name,
        active_workflow,
        active_profile_name,
        active_profile,
        project_name,
    })
}

/// Apply a CLI `--profile` override: the explicit profile wins over any workflow,
/// so the active workflow is cleared and `project.workflow`/`project.profile` are
/// updated to keep the engine banner consistent with the real resolved profile.
pub fn apply_profile_override(
    resolved: &mut ResolvedConfig,
    profile: Option<String>,
) -> Result<(), FlowError> {
    if let Some(prof_name) = profile {
        let prof = resolved
            .global
            .profiles
            .get(&prof_name)
            .cloned()
            .ok_or_else(|| FlowError::Config(format!("unknown profile '{prof_name}' in config")))?;
        resolved.active_workflow_name = None;
        resolved.active_workflow = None;
        resolved.active_profile_name = prof_name.clone();
        resolved.active_profile = prof;
        resolved.project.workflow = None;
        resolved.project.profile = Some(prof_name);
    }
    Ok(())
}

/// Effective per-step turn cap, shared by the native runner (via
/// `NativeOpenAiRunner::with_max_turns`) and the engine end-of-step check,
/// so runner stop and handoff stop stay aligned. Clamped to the safety cap.
pub fn effective_max_turns_per_step(project: &ProjectConfig) -> usize {
    crate::runners::native::resolve_max_tool_turns(project.max_turns_per_step)
}

/// The profile that drives the given phase under the active workflow/profile:
/// the workflow's per-phase profile when a workflow is active, otherwise the
/// active profile itself.
pub fn profile_for_phase(resolved: &ResolvedConfig, phase: PhaseKind) -> &ProfileConfig {
    if let Some(wf) = &resolved.active_workflow {
        let name = match phase {
            PhaseKind::Plan => &wf.plan,
            PhaseKind::Step => &wf.step,
            PhaseKind::Triage => &wf.triage,
            PhaseKind::Handoff => &wf.handoff,
            PhaseKind::Complete => &wf.complete,
        };
        if let Some(p) = resolved.global.profiles.get(name) {
            return p;
        }
    }
    &resolved.active_profile
}

/// Unified per-phase runner spec resolution: resolves the profile driving the
/// given phase and returns its runner spec (`runner` when set, legacy
/// per-phase field otherwise). Temporary shim for per-phase call-sites.
pub fn phase_runner_spec(resolved: &ResolvedConfig, phase: PhaseKind) -> &str {
    profile_for_phase(resolved, phase).phase_runner_spec(phase)
}

/// The provider serving the given phase: the `native:<name>` provider of the
/// phase's runner spec, if any. Per-phase isolation: providers configured for
/// other phases are never considered.
pub fn provider_for_phase(resolved: &ResolvedConfig, phase: PhaseKind) -> Option<&ProviderConfig> {
    phase_runner_spec(resolved, phase)
        .strip_prefix("native:")
        .and_then(|name| resolved.global.providers.get(name))
}

/// Timeout in seconds of the provider serving the given phase
/// (0 means "no timeout").
pub fn timeout_sec_for_phase(resolved: &ResolvedConfig, phase: PhaseKind) -> u64 {
    provider_for_phase(resolved, phase)
        .map(|p| p.timeout_sec)
        .unwrap_or(0)
}

/// `max_prompt_tokens` of the provider serving the given phase, with the
/// historical fallback when the phase has no native provider.
pub fn max_prompt_tokens_for_phase(resolved: &ResolvedConfig, phase: PhaseKind) -> usize {
    provider_for_phase(resolved, phase)
        .map(|p| p.max_prompt_tokens)
        .unwrap_or(28_000)
}

/// Runner specs of the phases actually driven by the active profile/workflow.
/// Temporary shim: delegates to [`phase_runner_spec`] per phase.
pub fn active_runner_specs(resolved: &ResolvedConfig) -> Vec<String> {
    let mut specs = Vec::new();
    if let Some(wf) = &resolved.active_workflow {
        for (name, phase) in [
            (&wf.plan, PhaseKind::Plan),
            (&wf.step, PhaseKind::Step),
            (&wf.triage, PhaseKind::Triage),
            (&wf.handoff, PhaseKind::Handoff),
            (&wf.complete, PhaseKind::Complete),
        ] {
            if let Some(p) = resolved.global.profiles.get(name) {
                specs.push(p.phase_runner_spec(phase).to_string());
            }
        }
    } else {
        let p = &resolved.active_profile;
        specs.push(p.phase_runner_spec(PhaseKind::Plan).to_string());
        specs.push(p.phase_runner_spec(PhaseKind::Step).to_string());
        specs.push(p.phase_runner_spec(PhaseKind::Triage).to_string());
        specs.push(p.phase_runner_spec(PhaseKind::Handoff).to_string());
        specs.push(p.phase_runner_spec(PhaseKind::Complete).to_string());
    }
    specs
}

/// The provider actually used by the runner specs of the active profile/workflow
/// (first `native:<provider>` spec wins). Providers unused by the active
/// configuration are never considered. Temporary shim keeping the legacy
/// global-first semantics; prefer [`provider_for_phase`] per phase.
pub fn used_provider(resolved: &ResolvedConfig) -> Option<&ProviderConfig> {
    active_runner_specs(resolved)
        .iter()
        .filter_map(|s| s.strip_prefix("native:"))
        .filter_map(|name| resolved.global.providers.get(name))
        .next()
}

/// Timeout in seconds of the provider actually used (0 means "no timeout").
pub fn provider_timeout_sec(resolved: &ResolvedConfig) -> u64 {
    used_provider(resolved).map(|p| p.timeout_sec).unwrap_or(0)
}

/// `max_prompt_tokens` of the provider actually used, with the historical fallback.
pub fn provider_prompt_tokens(resolved: &ResolvedConfig) -> usize {
    used_provider(resolved)
        .map(|p| p.max_prompt_tokens)
        .unwrap_or(28_000)
}

pub fn init_project_config(repo_dir: &Path, force: bool) -> Result<PathBuf, FlowError> {
    let path = repo_dir.join(".flow.toml");
    if path.exists() && !force {
        return Err(FlowError::Usage(format!(
            "{} already exists (pass --force to overwrite)",
            path.display()
        )));
    }

    let project_name = repo_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "project".to_string());

    let cfg = ProjectConfig {
        project: Some(project_name),
        workflow: Some("local".to_string()),
        profile: Some("local-fast".to_string()),
        pinned_skills: Vec::new(),
        max_turns_per_step: None,
        plan_gate_mode: None,
        verify: VerifyConfig::default(),
        git: GitConfig {
            remote: Some("origin".to_string()),
            branch: Some("main".to_string()),
            ..GitConfig::default()
        },
        deploy: DeployConfig::default(),
        complete: CompleteConfig::default(),
        context: ContextConfig::default(),
    };

    let serialized = toml::to_string_pretty(&cfg)
        .map_err(|e| FlowError::Config(format!("failed to serialize .flow.toml: {e}")))?;
    let with_comments = format!(
        "{serialized}\n# Optional execution & planning guardrails (uncomment to override defaults):\n\
         # max_turns_per_step = 25          # Per-step turn cap (default: 25) to avoid runaway retry loops\n\
         # plan_gate_mode = \"warn\"          # Plan Gate mode: \"warn\" (default) or \"block\" on risky combined refactors\n\
         # [verify]\n\
         # error_profile = \"auto\"           # Diagnostic extractor: \"auto\" | \"generic\" | \"cargo\" | \"ts\" | \"python\" | \"java\"\n"
    );
    fs::write(&path, with_comments)?;
    Ok(path)
}

pub fn setup_global_config(config_path: &Path, force: bool) -> Result<PathBuf, FlowError> {
    if config_path.exists() && !force {
        return Err(FlowError::Usage(format!(
            "{} already exists (pass --force to overwrite)",
            config_path.display()
        )));
    }
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)?;
        fs::create_dir_all(parent.join("prompts"))?;
    }
    let cfg = Config::default();
    let state_dir = expand_tilde(&cfg.state.db_path);
    if let Some(state_parent) = state_dir.parent() {
        fs::create_dir_all(state_parent)?;
    }
    let serialized = toml::to_string_pretty(&cfg)
        .map_err(|e| FlowError::Config(format!("failed to serialize config.toml: {e}")))?;
    let with_comments = format!(
        "{serialized}\n# Optional project-level guardrails (can be set per repo in .flow.toml):\n\
         # max_turns_per_step = 25          # Default per-step turn cap across runners (native & external)\n\
         # plan_gate_mode = \"warn\"          # \"warn\" (default) or \"block\" when a task mixes signature change + call-sites + tests\n\
         # [verify]\n\
         # error_profile = \"auto\"           # Diagnostic extractor: \"auto\" | \"generic\" | \"cargo\" | \"ts\" | \"python\" | \"java\"\n"
    );
    fs::write(config_path, with_comments)?;
    Ok(config_path.to_path_buf())
}

pub fn upgrade_global_config(config_path: &Path) -> Result<(PathBuf, Vec<String>), FlowError> {
    if !config_path.exists() {
        let created = setup_global_config(config_path, false)?;
        return Ok((created, vec!["created new global config.toml".to_string()]));
    }
    let raw = fs::read_to_string(config_path)?;
    // Legacy shim sections ([harriet], [integrations.*]) were removed in favor of
    // the declarative [hooks] section: fail with a clear, actionable error before
    // touching the file, so no user settings are lost.
    if let Ok(value) = toml::from_str::<toml::Value>(&raw) {
        for legacy in ["harriet", "integrations"] {
            if value.get(legacy).is_some() {
                return Err(FlowError::Config(format!(
                    "{} contains the legacy [{}] section, which is no longer supported. \
                     Remove it and migrate to the [hooks] section (declarative shell hooks: \
                     pre_exec, post_plan, pre_complete, memory_cmd). \
                     Your other settings are preserved.",
                    config_path.display(),
                    legacy
                )));
            }
        }
    }
    let mut cfg: Config = toml::from_str(&raw).map_err(|e| {
        FlowError::Config(format!("failed to parse {}: {e}", config_path.display()))
    })?;
    let defaults = Config::default();
    let mut notes = Vec::new();

    for (name, def_prof) in &defaults.profiles {
        if !cfg.profiles.contains_key(name) {
            cfg.profiles.insert(name.clone(), def_prof.clone());
            notes.push(format!("added missing profile '{name}'"));
        }
    }

    for (name, def_wf) in &defaults.workflows {
        if !cfg.workflows.contains_key(name) {
            cfg.workflows.insert(name.clone(), def_wf.clone());
            notes.push(format!("added missing workflow '{name}'"));
        }
    }

    if let Some(agy) = cfg.profiles.get_mut("agy") {
        if agy.max_prompt_tokens.is_none()
            && agy.max_chars_per_file.is_none()
            && agy.max_files_per_step == 3
        {
            agy.max_files_per_step = 10;
            agy.max_skills_per_step = 6;
            agy.max_prompt_tokens = Some(100_000);
            agy.max_chars_per_file = Some(40_000);
            notes.push(
                "upgraded 'agy' profile defaults (max_files_per_step=10, max_prompt_tokens=100000)"
                    .to_string(),
            );
        }
    }

    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)?;
        fs::create_dir_all(parent.join("prompts"))?;
    }
    let serialized = toml::to_string_pretty(&cfg)
        .map_err(|e| FlowError::Config(format!("failed to serialize config.toml: {e}")))?;
    fs::write(config_path, serialized)?;
    if notes.is_empty() {
        notes.push("schema refreshed (existing settings preserved)".to_string());
    }
    Ok((config_path.to_path_buf(), notes))
}
