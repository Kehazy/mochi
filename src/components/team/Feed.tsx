import { ArrowRight, SendHorizontal } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTeam } from "../../hooks/useTeam";
import { api } from "../../services/api";
import type { MissionState } from "../../services/mission";
import type { Profile, TeamMessage } from "../../services/types";
import { Markdown } from "../Markdown";
import { Mochi } from "../Mochi";
import { Select } from "../ui";
import { StatusLine } from "./AgentCard";
import { locale, tr } from "../../services/i18n";

const kindText: Partial<Record<TeamMessage["kind"], string>> = { help: tr("demande d'aide", "request for help"), result: tr("résultat", "result"), handoff: tr("travail confié", "work assigned") };

function Long({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  const long = text.length > 900 || text.split("\n").length > 14;
  return (
    <>
      <div className={long && !open ? "max-h-56 overflow-hidden [mask-image:linear-gradient(#000_70%,transparent)]" : ""}><Markdown text={text} /></div>
      {long && <button type="button" onClick={() => setOpen(!open)} className="mt-1.5 text-[13px] text-accent hover:underline">{open ? tr("Réduire", "Show less") : tr("Tout afficher", "Show all")}</button>}
    </>
  );
}

function Intervene({ s }: { s: MissionState }) {
  const attempt = useTeam((x) => x.attempt);
  const [to, setTo] = useState(s.mission.members.find((m) => m.manager)?.id ?? "");
  const [text, setText] = useState("");
  return (
    <form
      className="mx-6 mb-5 flex items-center rounded-xl border border-line bg-panel pl-2 focus-within:border-muted/60"
      onSubmit={(e) => {
        e.preventDefault();
        const value = text.trim();
        if (!value) return;
        setText("");
        void attempt(() => api.say(s.mission.id, to, value)).then((ok) => ok || setText(value));
      }}
    >
      <select value={to} onChange={(e) => setTo(e.target.value)} aria-label={tr("Destinataire", "Recipient")} className="h-11 cursor-pointer rounded-lg bg-panel px-2 text-[13.5px] text-muted focus:outline-none">
        {s.mission.members.map((m) => <option key={m.id} value={m.id}>{tr("À", "To")} {m.name}</option>)}
      </select>
      <input value={text} onChange={(e) => setText(e.target.value)} placeholder={tr("Intervenir dans la mission", "Step into the mission")} aria-label={tr("Message à un agent", "Message to an agent")} className="h-11 min-w-0 flex-1 bg-transparent px-2 placeholder:text-muted/80 focus:outline-none" />
      <button type="submit" aria-label={tr("Envoyer à l'agent", "Send to the agent")} disabled={!text.trim()} className="mr-1.5 grid size-8 place-items-center rounded-lg bg-accent text-accent-ink transition disabled:bg-raised disabled:text-muted">
        <SendHorizontal size={15} />
      </button>
    </form>
  );
}

export function Feed({ s }: { s: MissionState }) {
  const members = s.mission.members;
  const agents = useMemo(() => new Map<string, Profile>(members.map((m) => [m.id, m])), [members]);
  const name = (id: string) => (id === "all" ? tr("toute l'équipe", "the whole team") : (agents.get(id)?.name ?? id));
  const [filter, setFilter] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const shown = s.messages.filter((m) => !filter || m.sender === filter || m.recipient === filter || m.recipient === "all");
  const busy = members.filter((m) => ["working", "queued"].includes(s.statuses[m.id]?.[0]));

  useEffect(() => {
    if (stick.current) box.current?.scrollTo({ top: box.current.scrollHeight });
  }, [s.messages, s.live, s.approvals]);

  return (
    <div className="flex h-full flex-col">
      <div className="flex items-center gap-3 px-6 pt-4">
        <Select value={filter} onChange={(e) => setFilter(e.target.value)} aria-label={tr("Filtrer les échanges", "Filter messages")} className="max-w-56">
          <option value="">{tr("Tous les échanges", "All messages")}</option>
          {members.map((m) => <option key={m.id} value={m.id}>{tr("Avec", "With")} {m.name}</option>)}
        </Select>
        <span className="text-[13px] tabular-nums text-muted">{shown.length} message{shown.length > 1 ? "s" : ""}</span>
      </div>
      <div
        ref={box}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
        }}
        className="min-h-0 flex-1 space-y-5 overflow-y-auto px-6 py-5"
      >
        {shown.map((m) => {
          if (m.sender === "system") return <p key={m.id} className="selectable max-w-3xl text-[13px] text-warn">{m.content}</p>;
          const a = agents.get(m.sender);
          return (
            <article key={m.id} className="flex max-w-3xl gap-3.5">
              <span className="w-9 shrink-0 pt-0.5">
                {a ? <Mochi size={36} color={a.color} avatar={a.avatar} /> : <span className="grid size-9 place-items-center rounded-full bg-raised text-[13px] font-semibold">{tr("V", "Y")}</span>}
              </span>
              <div className="min-w-0 flex-1">
                <header className="mb-1 flex flex-wrap items-center gap-x-2 text-[13.5px]">
                  <span className="font-semibold" style={{ color: a && `color-mix(in oklab, ${a.color} 72%, var(--ink))` }}>{m.sender === "user" ? tr("Vous", "You") : name(m.sender)}</span>
                  <ArrowRight size={13} className="text-muted" aria-label={tr("à", "to")} />
                  <span>{m.recipient === "user" ? tr("vous", "you") : name(m.recipient)}</span>
                  <span className="text-muted">{[kindText[m.kind], m.task_id].filter(Boolean).join(", ")}</span>
                  <time className="ml-auto text-xs tabular-nums text-muted">{new Date(m.created_at).toLocaleTimeString(locale())}</time>
                </header>
                <Long text={m.content} />
              </div>
            </article>
          );
        })}
        {busy.map((m) => (
          <div key={m.id} className="flex max-w-3xl items-start gap-3.5" role="status">
            <Mochi size={36} color={m.color} avatar={m.avatar} mood="thinking" />
            <div className="min-w-0 pt-1">
              <span className="flex items-center gap-2.5 text-[13.5px]">
                <span className="font-semibold">{m.name}</span>
                <StatusLine status={s.statuses[m.id][0]} live={s.live[m.id]} />
              </span>
              {s.live[m.id]?.text && <p className="mt-1 line-clamp-3 text-[13.5px] text-muted">{s.live[m.id].text}</p>}
            </div>
          </div>
        ))}
      </div>
      {s.running && <Intervene s={s} />}
    </div>
  );
}
