use super::*;
use crate::security::paths;
use serde_json::json;

pub struct UpdatePlan;

#[async_trait]
impl Tool for UpdatePlan {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "update_plan",
            description: "Crée ou met à jour le plan de la tâche, affiché en direct à l'utilisateur. Envoie toujours la liste complète des étapes. À utiliser dès qu'une tâche demande plusieurs actions, puis à chaque changement d'état d'une étape.",
            schema: json!({"type": "object", "required": ["objective", "steps"], "properties": {
                "objective": {"type": "string", "description": "But de la tâche en une phrase"},
                "steps": {"type": "array", "items": {"type": "object", "required": ["title", "status"], "properties": {
                    "title": {"type": "string"},
                    "status": {"type": "string", "enum": ["pending", "in_progress", "done", "failed", "skipped"]},
                    "priority": {"type": "string", "enum": ["high", "normal", "low"]},
                    "note": {"type": "string", "description": "Résultat obtenu ou raison d'un échec"}
                }}}
            }}),
        }
    }
    fn label(&self, _: &Value) -> String {
        "Mettre à jour le plan".into()
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let plan: Plan = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
        plan.validate()?;
        ctx.store.set_plan(&ctx.conversation_id, Some(&plan)).map_err(|e| e.to_string())?;
        let text = format!("Plan enregistré : {}.", plan.progress());
        Ok(ToolOutput { text, signal: Some(Signal::Plan(plan)), ..Default::default() })
    }
}

pub struct SetWorkspace;

#[async_trait]
impl Tool for SetWorkspace {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "set_workspace",
            description: "Propose à l'utilisateur d'ouvrir un dossier comme dossier de travail. À utiliser quand il a indiqué un chemin précis. Le dossier doit déjà exister.",
            schema: json!({"type": "object", "required": ["path"], "properties": {
                "path": {"type": "string", "description": "Chemin complet, par exemple C:\\Users\\nom\\projets\\app"}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        format!("Ouvrir le dossier {}", s(input, "path"))
    }
    async fn assess(&self, _: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let path = paths::check_workspace(s(input, "path"))?;
        Ok(Assessment::ask(
            Risk::Critical,
            "MOCHI pourra lire les fichiers de ce dossier.",
            Preview::Text { text: path.display().to_string() },
        ))
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let path = paths::check_workspace(s(input, "path"))?;
        ctx.store
            .set_workspace(&ctx.conversation_id, Some(&path.to_string_lossy()))
            .map_err(|e| e.to_string())?;
        Ok(ToolOutput {
            text: format!("Dossier de travail : {}", path.display()),
            signal: Some(Signal::Workspace(path)),
            ..Default::default()
        })
    }
}
