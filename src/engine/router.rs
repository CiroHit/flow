use std::sync::Arc;

use crate::config::ResolvedConfig;
use crate::error::FlowError;
use crate::policy::harriet::HarrietPolicyGate;
use crate::runners::cli::GenericCliAdapter;
use crate::runners::native::NativeOpenAiRunner;
use crate::runners::pidev::PiDevAdapter;
use crate::runners::{PhaseKind, PhaseRunner};

pub struct PhaseRouter {
    plan: Arc<dyn PhaseRunner>,
    step: Arc<dyn PhaseRunner>,
    triage: Arc<dyn PhaseRunner>,
    handoff: Arc<dyn PhaseRunner>,
    complete: Arc<dyn PhaseRunner>,
}

impl PhaseRouter {
    pub fn from_config(cfg: &ResolvedConfig) -> Result<Self, FlowError> {
        let p = &cfg.active_profile;
        Ok(Self {
            plan: resolve_runner(&p.plan_runner, cfg)?,
            step: resolve_runner(&p.step_runner, cfg)?,
            triage: resolve_runner(&p.triage_runner, cfg)?,
            handoff: resolve_runner(&p.handoff_runner, cfg)?,
            complete: resolve_runner(&p.complete_runner, cfg)?,
        })
    }

    pub fn single(runner: Arc<dyn PhaseRunner>) -> Self {
        Self {
            plan: runner.clone(),
            step: runner.clone(),
            triage: runner.clone(),
            handoff: runner.clone(),
            complete: runner,
        }
    }

    pub fn for_phase(&self, phase: PhaseKind) -> &dyn PhaseRunner {
        match phase {
            PhaseKind::Plan => self.plan.as_ref(),
            PhaseKind::Step => self.step.as_ref(),
            PhaseKind::Triage => self.triage.as_ref(),
            PhaseKind::Handoff => self.handoff.as_ref(),
            PhaseKind::Complete => self.complete.as_ref(),
        }
    }
}

pub fn resolve_runner(spec: &str, cfg: &ResolvedConfig) -> Result<Arc<dyn PhaseRunner>, FlowError> {
    let (base_spec, inline_model) = match spec.split_once('@') {
        Some((r, m)) if !m.trim().is_empty() => (r, Some(m.trim().to_string())),
        _ => (spec, None),
    };
    let model = inline_model.or_else(|| cfg.active_profile.model.clone());

    match base_spec {
        "pi-dev" => return Ok(Arc::new(PiDevAdapter::default().with_model(model))),
        "agy" => return Ok(Arc::new(GenericCliAdapter::agy().with_model(model))),
        "opencode" => return Ok(Arc::new(GenericCliAdapter::opencode().with_model(model))),
        "codex" => return Ok(Arc::new(GenericCliAdapter::codex().with_model(model))),
        "lens" => return Ok(Arc::new(GenericCliAdapter::lens())),
        _ => {}
    }
    if let Some(prov_name) = spec.strip_prefix("native:") {
        let provider = cfg
            .global
            .providers
            .get(prov_name)
            .cloned()
            .ok_or_else(|| {
                FlowError::Config(format!(
                    "unknown provider '{prov_name}' in runner spec '{spec}'"
                ))
            })?;
        let policy = HarrietPolicyGate::from_config(&cfg.global.harriet);
        return Ok(Arc::new(
            NativeOpenAiRunner::new(spec, provider).with_policy(policy),
        ));
    }
    Err(FlowError::Config(format!(
        "unsupported runner spec: '{spec}'"
    )))
}
