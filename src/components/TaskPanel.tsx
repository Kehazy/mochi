import { Circle, CircleCheck, CircleSlash, CircleX, Globe, LoaderCircle, MousePointerClick, Plug, Terminal } from "lucide-react";
import type { ReactNode } from "react";
import { summarize, type Session } from "../services/session";
import type { StepStatus } from "../services/types";
import { locale, tr } from "../services/i18n";

const fileStates = { created: tr("créé", "created"), modified: tr("modifié", "modified"), trashed: tr("corbeille", "recycled") };

const marks: Record<StepStatus, ReactNode> = {
  pending: <Circle size={16} className="text-muted" aria-label={tr("À faire", "To do")} />,
  in_progress: <LoaderCircle size={16} className="animate-spin text-accent" aria-label={tr("En cours", "Running")} />,
  done: <CircleCheck size={16} className="text-ok" aria-label={tr("Terminée", "Completed")} />,
  failed: <CircleX size={16} className="text-danger" aria-label={tr("Échouée", "Failed")} />,
  skipped: <CircleSlash size={16} className="text-muted" aria-label={tr("Passée", "Skipped")} />,
};

function Section({ title, aside, children }: { title: string; aside?: ReactNode; children: ReactNode }) {
  return (
    <section className="border-b border-line px-5 py-5 last:border-0">
      <header className="mb-3 flex items-baseline justify-between gap-3">
        <h2 className="font-semibold">{title}</h2>
        <span className="text-[13px] tabular-nums text-muted">{aside}</span>
      </header>
      {children}
    </section>
  );
}

export function TaskPanel({ session }: { session: Session }) {
  const { conversation, runs, actions, tasks, running } = session;
  const plan = conversation.plan;
  const run = runs.at(-1);
  const sum = summarize(actions.filter((a) => a.run_id === run?.id));
  const closed = plan?.steps.filter((s) => s.status !== "pending" && s.status !== "in_progress").length ?? 0;
  const nothing = !sum.files.length && !sum.other.length && !sum.failed && !sum.denied;
  return (
    <aside aria-label={tr("Tâche en cours", "Current task")} className="h-full overflow-y-auto">
      <Section title="Plan" aside={plan && tr(`${closed} sur ${plan.steps.length}`, `${closed} of ${plan.steps.length}`)}>
        {plan ? (
          <>
            <div className="mb-4 h-1 overflow-hidden rounded-full bg-line">
              <div className="h-full origin-left rounded-full bg-accent transition-transform duration-500" style={{ transform: `scaleX(${closed / plan.steps.length})` }} />
            </div>
            <p className="selectable mb-3 text-[13px] text-muted">{plan.objective}</p>
            <ol className="space-y-2.5">
              {plan.steps.map((s, i) => (
                <li key={i} className="flex gap-2.5">
                  <span className="mt-[3px] shrink-0">{s.status === "in_progress" && !running ? marks.pending : marks[s.status]}</span>
                  <span className="min-w-0">
                    <span className={s.status === "skipped" ? "text-muted line-through" : ""}>{s.title}</span>
                    {s.priority === "high" && <span className="ml-2 text-xs text-warn">{tr("prioritaire", "priority")}</span>}
                    {s.note && <span className="selectable block text-[13px] text-muted">{s.note}</span>}
                  </span>
                </li>
              ))}
            </ol>
          </>
        ) : (
          <p className="text-[13px] text-muted">{tr("MOCHI affiche ici ses étapes quand une tâche en demande plusieurs.", "MOCHI shows its steps here when a task needs several.")}</p>
        )}
      </Section>
      <Section title={tr("Actions vérifiées", "Verified actions")}>
        {nothing ? (
          <p className="text-[13px] text-muted">{tr("Aucun fichier modifié et aucune commande lancée par la dernière demande.", "No files modified and no commands run by the last request.")}</p>
        ) : (
          <ul className="space-y-1.5 text-[13px]">
            {sum.files.map((f) => (
              <li key={f.path} className="flex items-baseline gap-2">
                <span className="selectable min-w-0 flex-1 truncate font-mono text-[12.5px]" title={f.path}>{f.path}</span>
                {f.added > 0 && <span className="tabular-nums text-ok">+{f.added}</span>}
                {f.removed > 0 && <span className="tabular-nums text-danger">−{f.removed}</span>}
                <span className="text-muted">{fileStates[f.state]}</span>
              </li>
            ))}
            {sum.other.map((e, i) => (
              <li key={i} className="flex items-center gap-2">
                {e.kind === "screen" ? <MousePointerClick size={13} className="shrink-0 text-muted" /> : e.kind === "command" ? <Terminal size={13} className="shrink-0 text-muted" /> : e.kind === "mcp" ? <Plug size={13} className="shrink-0 text-muted" /> : e.kind === "http_sent" || e.kind === "opened" ? <Globe size={13} className="shrink-0 text-muted" /> : null}
                <span className="selectable min-w-0 flex-1 truncate font-mono text-[12.5px]">
                  {e.kind === "command" ? e.command : e.kind === "http_sent" ? `${e.method} ${e.url}` : e.kind === "screen" ? `${e.app} : ${e.action}` : e.kind === "mcp" ? `${e.server} : ${e.tool}` : e.kind === "opened" ? `${tr("Ouvert :", "Opened:")} ${e.target}` : `${e.from} → ${e.to}`}
                </span>
                {e.kind === "command" && <span className={e.exit_code === 0 ? "text-ok" : "text-danger"}>{e.exit_code === null ? tr("arrêtée", "stopped") : `code ${e.exit_code}`}</span>}
                {e.kind === "http_sent" && <span className={e.status < 400 ? "text-ok" : "text-danger"}>{e.status}</span>}
              </li>
            ))}
            {sum.failed > 0 && <li className="text-danger">{sum.failed} action{sum.failed > 1 ? "s" : ""} {tr("en échec", "failed")}</li>}
            {sum.denied > 0 && <li className="text-warn">{sum.denied} action{sum.denied > 1 ? "s" : ""} {tr(sum.denied > 1 ? "refusées" : "refusée", "refused")}</li>}
          </ul>
        )}
      </Section>
      {tasks.length > 0 && (
        <Section title={tr("Tâches du projet", "Project tasks")} aside={tr(`${tasks.filter((t) => t.status === "done").length} sur ${tasks.length}`, `${tasks.filter((t) => t.status === "done").length} of ${tasks.length}`)}>
          <ul className="space-y-2 text-[13.5px]">
            {tasks.map((t) => (
              <li key={t.id} className="flex gap-2.5">
                <span className="mt-0.5">{t.status === "done" ? marks.done : t.status === "doing" ? <Circle size={16} className="text-accent" aria-label={tr("Commencée", "Started")} /> : marks.pending}</span>
                <span className={t.status === "done" ? "text-muted" : ""}>{t.title}</span>
              </li>
            ))}
          </ul>
        </Section>
      )}
      {run && run.input_tokens + run.output_tokens > 0 && (
        <Section title={tr("Consommation", "Usage")}>
          <p className="text-[13px] tabular-nums text-muted">
            {run.input_tokens.toLocaleString(locale())} {tr("jetons envoyés", "tokens sent")}, {run.output_tokens.toLocaleString(locale())} {tr("reçus", "received")}
          </p>
        </Section>
      )}
    </aside>
  );
}
