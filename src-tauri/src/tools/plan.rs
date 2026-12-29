use super::*;
use crate::security::paths;
use serde_json::json;

pub struct UpdatePlan;

#[async_trait]
impl Tool for UpdatePlan {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "update_plan",
            description: tr!("Crée ou met à jour le plan de la tâche, affiché en direct à l'utilisateur. Envoie toujours la liste complète des étapes. À utiliser dès qu'une tâche demande plusieurs actions, puis à chaque changement d'état d'une étape.", "Creates or updates the task plan, shown live to the user. Always send the full list of steps. Use it as soon as a task needs several actions, then whenever a step changes state."),
            schema: json!({"type": "object", "required": ["objective", "steps"], "properties": {
                "objective": {"type": "string", "description": tr!("But de la tâche en une phrase", "Goal of the task in one sentence")},
                "steps": {"type": "array", "items": {"type": "object", "required": ["title", "status"], "properties": {
                    "title": {"type": "string"},
                    "status": {"type": "string", "enum": ["pending", "in_progress", "done", "failed", "skipped"]},
                    "priority": {"type": "string", "enum": ["high", "normal", "low"]},
                    "note": {"type": "string", "description": tr!("Résultat obtenu ou raison d'un échec", "Result obtained or reason for a failure")}
                }}}
            }}),
        }
    }
    fn label(&self, _: &Value) -> String {
        tr!("Mettre à jour le plan", "Update the plan").into()
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let plan: Plan = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
        plan.validate()?;
        ctx.store.set_plan(&ctx.conversation_id, Some(&plan)).map_err(|e| e.to_string())?;
        let text = trf!("Plan enregistré : {}.", "Plan saved: {}.", plan.progress());
        Ok(ToolOutput { text, signal: Some(Signal::Plan(plan)), ..Default::default() })
    }
}

pub struct SetWorkspace;

#[async_trait]
impl Tool for SetWorkspace {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "set_workspace",
            description: tr!("Propose à l'utilisateur d'ouvrir un dossier comme dossier de travail. À utiliser quand il a indiqué un chemin précis. Le dossier doit déjà exister.", "Offers the user to open a folder as the working folder. Use it when they gave a specific path. The folder must already exist."),
            schema: json!({"type": "object", "required": ["path"], "properties": {
                "path": {"type": "string", "description": if cfg!(windows) { tr!("Chemin complet, par exemple C:\\Users\\nom\\projets\\app", "Full path, for example C:\\Users\\name\\projects\\app") } else { tr!("Chemin complet, par exemple /home/nom/projets/app", "Full path, for example /home/name/projects/app") }}
            }}),
        }
    }
    fn label(&self, input: &Value) -> String {
        trf!("Ouvrir le dossier {}", "Open folder {}", s(input, "path"))
    }
    async fn assess(&self, _: &ToolCtx, input: &Value) -> Result<Assessment, String> {
        let path = paths::check_workspace(s(input, "path"))?;
        Ok(Assessment::ask(
            Risk::Critical,
            tr!("MOCHI pourra lire les fichiers de ce dossier.", "MOCHI will be able to read the files in this folder."),
            Preview::Text { text: path.display().to_string() },
        ))
    }
    async fn run(&self, ctx: &ToolCtx, input: &Value, _: &Assessment) -> Result<ToolOutput, String> {
        let path = paths::check_workspace(s(input, "path"))?;
        ctx.store
            .set_workspace(&ctx.conversation_id, Some(&path.to_string_lossy()))
            .map_err(|e| e.to_string())?;
        Ok(ToolOutput {
            text: trf!("Dossier de travail : {}", "Working folder: {}", path.display()),
            signal: Some(Signal::Workspace(path)),
            ..Default::default()
        })
    }
}
