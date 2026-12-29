import { ArrowDown, ChevronRight, CircleAlert } from "lucide-react";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { useApp } from "../hooks/useApp";
import { pictureUrl } from "../services/image";
import type { Session } from "../services/session";
import type { Action, Message, Run } from "../services/types";
import { ActionItem } from "./ActionItem";
import { Correct } from "./Correct";
import { Markdown } from "./Markdown";
import { Mochi, type Mood } from "./Mochi";
import { Button, IconButton } from "./ui";
import { tr } from "../services/i18n";

function Thinking({ text, live }: { text: string; live?: boolean }) {
  return (
    <details className="group text-[13.5px] text-muted" open={live}>
      <summary className="flex list-none items-center gap-2 rounded-lg px-2 py-1 hover:text-ink">
        <ChevronRight size={14} className="transition-transform group-open:rotate-90" />
        {tr("Réflexion", "Reasoning")}
      </summary>
      <div className="selectable ml-8 max-h-60 overflow-auto whitespace-pre-wrap pb-1">{text}</div>
    </details>
  );
}

const Assistant = memo(function Assistant({ message, actions, outputs }: { message: Message; actions: Map<string, Action>; outputs: Record<string, string> }) {
  return (
    <div className="space-y-2">
      {message.blocks.map((b, i) => {
        if (b.type === "text" && b.text.trim()) return <div key={i} className="py-1"><Markdown text={b.text} /></div>;
        if (b.type === "opaque" && b.summary.trim()) return <Thinking key={i} text={b.summary} />;
        if (b.type === "tool_use") {
          const a = actions.get(b.id);
          // Le plan est déjà affiché à droite : seul un échec mérite une ligne ici.
          if (a?.tool === "update_plan" && a.status === "ok") return null;
          return a && <ActionItem key={b.id} action={a} live={outputs[a.id]} />;
        }
        return null;
      })}
    </div>
  );
});

function RunEnd({ run }: { run: Run }) {
  const send = useApp((s) => s.send);
  if (run.status === "completed" || run.status === "running") return null;
  const text = {
    cancelled: tr("Tâche arrêtée.", "Task stopped."),
    interrupted: tr("Tâche interrompue par la fermeture de MOCHI.", "Task interrupted because MOCHI was closed."),
    limit: run.error ?? tr("Limite d'étapes atteinte.", "Step limit reached."),
    failed: run.error ?? tr("La tâche a échoué.", "The task failed."),
  }[run.status];
  return (
    <div className={`flex flex-wrap items-center gap-3 rounded-xl border px-4 py-3 ${run.status === "failed" ? "border-danger/45" : "border-line"}`}>
      <CircleAlert size={17} className={run.status === "failed" ? "text-danger" : "text-muted"} />
      <span className="selectable min-w-0 flex-1 break-words">{text}</span>
      <Button onClick={() => void send(run.status === "failed" ? tr("Réessaie.", "Try again.") : tr("Continue.", "Continue."))}>{run.status === "failed" ? tr("Réessayer", "Try again") : tr("Continuer", "Continue")}</Button>
    </div>
  );
}

const phases = { thinking: tr("Réfléchit", "Thinking"), writing: tr("Rédige", "Writing"), tool: tr("Exécute", "Running"), approval: tr("Attend votre accord", "Waiting for your approval") };

export function moodOf(s: Session): Mood {
  if (!s.running) return s.runs.at(-1)?.status === "failed" ? "failed" : "idle";
  return s.phase === "approval" ? "waiting" : s.phase === "tool" ? "working" : "thinking";
}

export function MessageList({ session }: { session: Session }) {
  const box = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const [away, setAway] = useState(false);
  const actions = useMemo(() => new Map(session.actions.map((a) => [a.tool_use_id, a])), [session.actions]);
  const visible = session.messages.filter((m) => m.role === "assistant" || m.blocks.some((b) => b.type === "text" || b.type === "image"));
  const last = session.runs.at(-1);
  const remembers = useApp((s) => s.boot!.settings.memory_enabled && s.boot!.settings.plugins.memory?.enabled !== false);

  const toEnd = () => box.current?.scrollTo({ top: box.current.scrollHeight });
  useEffect(() => {
    if (stick.current) toEnd();
  }, [session]);

  return (
    <div className="relative min-h-0 flex-1">
      <div
        ref={box}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
          setAway(!stick.current);
        }}
        className="h-full overflow-y-auto"
      >
        <div className="mx-auto max-w-3xl space-y-5 px-6 pb-10 pt-6">
          {visible.map((m) =>
            m.role === "user" ? (
              <div key={m.id} className="flex justify-end pt-3">
                <div className="selectable max-w-[85%] whitespace-pre-wrap break-words rounded-2xl rounded-br-md bg-raised px-4 py-2.5">
                  {m.blocks.some((b) => b.type === "image") && (
                    <div className="flex flex-wrap gap-2 py-1">
                      {m.blocks.map((b, i) => b.type === "image" && <img key={i} src={pictureUrl(b)} alt={tr("Image envoyée", "Sent image")} className="max-h-64 max-w-full rounded-lg" />)}
                    </div>
                  )}
                  {m.blocks.map((b) => (b.type === "text" ? b.text : "")).join("")}
                </div>
              </div>
            ) : (
              <Assistant key={m.id} message={m} actions={actions} outputs={session.outputs} />
            ),
          )}
          {session.liveThinking && !session.liveText && <Thinking text={session.liveThinking} live />}
          {session.liveText && <Markdown text={session.liveText} />}
          {session.running && (
            <div role="status" className="flex items-center gap-3 text-muted">
              <Mochi mood={moodOf(session)} size={30} />
              <span className="min-w-0 truncate">
                {session.phase === "thinking" && session.phaseDetail ? session.phaseDetail : phases[session.phase ?? "thinking"]}
                {session.phase === "tool" && session.phaseDetail ? `${tr(" :", ":")} ${session.phaseDetail}` : "…"}
              </span>
            </div>
          )}
          {session.notice && <p className="text-[13px] text-warn">{session.notice}</p>}
          {!session.running && last && <RunEnd run={last} />}
          {!session.running && last?.status === "completed" && remembers && <Correct key={last.id} />}
        </div>
      </div>
      {away && (
        <IconButton label={tr("Aller à la fin", "Go to the end")} onClick={toEnd} className="absolute bottom-3 left-1/2 -translate-x-1/2 border border-line bg-raised shadow-lg">
          <ArrowDown size={16} />
        </IconButton>
      )}
    </div>
  );
}
