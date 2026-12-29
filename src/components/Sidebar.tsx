import { Brain, Download, GraduationCap, Pencil, Plus, ScrollText, Search, Settings, Trash2, Users } from "lucide-react";
import { useMemo, useState } from "react";
import { useApp } from "../hooks/useApp";
import { useTeam } from "../hooks/useTeam";
import type { Conversation } from "../services/types";
import { Mochi } from "./Mochi";
import { Button, IconButton } from "./ui";
import { tr } from "../services/i18n";

function groupOf(iso: string) {
  const start = new Date();
  start.setHours(0, 0, 0, 0);
  const days = (start.getTime() - new Date(iso).getTime()) / 86_400_000;
  return days <= 0 ? tr("Aujourd'hui", "Today") : days <= 1 ? tr("Hier", "Yesterday") : days <= 7 ? tr("Cette semaine", "This week") : tr("Plus ancien", "Older");
}

function Item({ c }: { c: Conversation }) {
  const { currentId, view, running, waiting, open, rename, remove } = useApp();
  const [mode, setMode] = useState<"view" | "edit" | "delete">("view");
  const [title, setTitle] = useState(c.title);
  const selected = view === "chat" && currentId === c.id;

  if (mode === "delete") {
    return (
      <div className="rounded-lg border border-danger/40 p-2.5">
        <p className="mb-2 text-[13px]">{tr("Supprimer définitivement cette conversation ?", "Permanently delete this conversation?")}</p>
        <div className="flex gap-2">
          <Button tone="danger" className="h-7 px-2.5 text-[13px]" onClick={() => { setMode("view"); void remove(c.id); }}>{tr("Supprimer", "Delete")}</Button>
          <Button className="h-7 px-2.5 text-[13px]" onClick={() => setMode("view")}>{tr("Garder", "Keep")}</Button>
        </div>
      </div>
    );
  }
  if (mode === "edit") {
    const save = () => {
      setMode("view");
      if (title.trim() && title !== c.title) void rename(c.id, title);
    };
    return (
      <input
        autoFocus
        value={title}
        aria-label={tr("Titre de la conversation", "Conversation title")}
        onChange={(e) => setTitle(e.target.value)}
        onBlur={save}
        onKeyDown={(e) => {
          if (e.key === "Enter") save();
          if (e.key === "Escape") setMode("view");
        }}
        className="h-9 w-full rounded-lg border border-accent bg-bg px-2.5 focus:outline-none"
      />
    );
  }
  return (
    <div className={`group flex h-9 items-center rounded-lg pr-1 transition ${selected ? "bg-raised" : "hover:bg-raised/60"}`}>
      <button type="button" aria-current={selected} onClick={() => void open(c.id)} title={c.title} className="flex h-full min-w-0 flex-1 items-center gap-2 pl-2.5 text-left">
        {running[c.id] && <span aria-label={waiting[c.id] ? tr("Attend votre accord", "Waiting for your approval") : tr("En cours", "Running")} className={`size-2 shrink-0 animate-pulse rounded-full ${waiting[c.id] ? "bg-warn" : "bg-accent"}`} />}
        <span className={`truncate ${selected ? "" : "text-muted group-hover:text-ink"}`}>{c.title}</span>
      </button>
      <div className="hidden group-focus-within:flex group-hover:flex">
        <IconButton label={tr("Renommer", "Rename")} className="size-7" onClick={() => { setTitle(c.title); setMode("edit"); }}><Pencil size={13} /></IconButton>
        {!running[c.id] && <IconButton label={tr("Supprimer", "Delete")} className="size-7" onClick={() => setMode("delete")}><Trash2 size={13} /></IconButton>}
      </div>
    </div>
  );
}

export function Sidebar() {
  const { conversations, query, view, boot, refresh, startNew, show, update, proposals } = useApp();
  const missions = useTeam((s) => s.running.length);
  const waiting = useTeam((s) => Object.values(s.waiting).some((n) => n > 0));
  const groups = useMemo(() => {
    const map = new Map<string, Conversation[]>();
    for (const c of conversations) {
      const g = groupOf(c.updated_at);
      map.set(g, [...(map.get(g) ?? []), c]);
    }
    return [...map];
  }, [conversations]);
  const link = (active: boolean) => `flex h-9 w-full items-center gap-2.5 rounded-lg px-2.5 transition ${active ? "bg-raised" : "text-muted hover:bg-raised/60 hover:text-ink"}`;

  return (
    <nav aria-label={tr("Conversations", "Conversations")} className="flex w-60 shrink-0 flex-col border-r border-line bg-panel lg:w-68">
      <div className="flex items-center gap-2.5 px-5 pb-4 pt-5">
        <Mochi size={28} />
        <span className="text-lg font-bold tracking-[0.08em]">MOCHI</span>
      </div>
      <div className="space-y-2 px-3">
        <Button className="w-full" onClick={startNew} title="Ctrl+N">
          <Plus size={16} /> {tr("Nouvelle conversation", "New conversation")}
        </Button>
        <label className="flex h-9 items-center gap-2 rounded-lg px-2.5 text-muted focus-within:text-ink">
          <Search size={15} />
          <input value={query} onChange={(e) => void refresh(e.target.value)} placeholder={tr("Rechercher", "Search")} aria-label={tr("Rechercher dans les conversations", "Search conversations")} className="min-w-0 flex-1 bg-transparent placeholder:text-muted focus:outline-none" />
        </label>
      </div>
      <div className="mt-2 min-h-0 flex-1 space-y-4 overflow-y-auto px-3 pb-4">
        {groups.map(([name, list]) => (
          <section key={name}>
            <h2 className="px-2.5 pb-1 text-xs text-muted">{name}</h2>
            <div className="space-y-0.5">{list.map((c) => <Item key={c.id} c={c} />)}</div>
          </section>
        ))}
        {!conversations.length && <p className="px-2.5 pt-2 text-[13px] text-muted">{query ? tr("Aucune conversation trouvée.", "No conversations found.") : tr("Vos conversations apparaîtront ici.", "Your conversations will appear here.")}</p>}
      </div>
      <div className="space-y-0.5 border-t border-line p-3">
        {update && (
          <button type="button" className="flex h-9 w-full items-center gap-2.5 rounded-lg px-2.5 text-accent transition hover:bg-raised/60" onClick={() => show("settings", "general")}>
            <Download size={16} /> <span className="truncate">{tr(`Version ${update.version} disponible`, `Version ${update.version} available`)}</span>
          </button>
        )}
        <button type="button" className={link(view === "team")} onClick={() => show("team")}>
          <Users size={16} /> {tr("Équipe", "Team")}
          {missions > 0 && (
            <span className={`ml-auto flex items-center gap-1.5 text-xs ${waiting ? "text-warn" : "text-accent"}`}>
              <span className={`size-2 animate-pulse rounded-full ${waiting ? "bg-warn" : "bg-accent"}`} />
              {waiting ? tr("Accord demandé", "Approval needed") : tr(`${missions} en cours`, `${missions} running`)}
            </span>
          )}
        </button>
        <button type="button" className={link(view === "brain")} onClick={() => show("brain")}><Brain size={16} /> Mochi Brain</button>
        <button type="button" className={link(view === "learning")} onClick={() => show("learning")}>
          <GraduationCap size={16} /> {tr("Apprentissage", "Learning")}
          {proposals > 0 && <span className="ml-auto text-xs text-warn">{tr(`${proposals} à valider`, `${proposals} to approve`)}</span>}
        </button>
        <button type="button" className={link(view === "journal")} onClick={() => show("journal")}><ScrollText size={16} /> {tr("Journal des actions", "Action log")}</button>
        <button type="button" className={link(view === "settings")} onClick={() => show("settings")}>
          <Settings size={16} /> {tr("Paramètres", "Settings")} <span className="ml-auto text-xs text-muted">{boot?.version}</span>
        </button>
      </div>
    </nav>
  );
}
