import { useEffect, useState } from "react";
import { ActionItem } from "../components/ActionItem";
import { Input, when } from "../components/ui";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import type { Action } from "../services/types";
import { tr } from "../services/i18n";

export function JournalPage() {
  const { fail, running } = useApp();
  const [actions, setActions] = useState<Action[] | null>(null);
  const [query, setQuery] = useState("");
  useEffect(() => void api.actions().then(setActions, fail), [fail, running]);
  const q = query.toLowerCase();
  const shown = (actions ?? []).filter((a) => `${a.label} ${a.tool}`.toLowerCase().includes(q));
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-4xl px-8 py-10">
        <h1 className="text-2xl font-semibold tracking-tight">{tr("Journal des actions", "Action log")}</h1>
        <p className="mt-1 text-muted">{tr("Les 500 dernières actions demandées par l'agent, y compris celles que vous avez refusées. Il est conservé même si vous supprimez une conversation.", "The last 500 actions requested by the agent, including those you refused. The log is kept even if you delete a conversation.")}</p>
        <Input value={query} onChange={(e) => setQuery(e.target.value)} placeholder={tr("Filtrer", "Filter")} aria-label={tr("Filtrer le journal", "Filter the log")} className="mt-6 max-w-sm" />
        <ul className="mt-4 divide-y divide-line">
          {shown.map((a) => (
            <li key={a.id} className="grid grid-cols-[7.5rem_minmax(0,1fr)] items-start gap-2 py-1">
              <time className="pt-1.5 text-[13px] tabular-nums text-muted">{when(a.created_at)}</time>
              <ActionItem action={a} />
            </li>
          ))}
        </ul>
        {actions && !shown.length && <p className="mt-6 text-muted">{query ? tr("Aucune action ne correspond.", "No matching actions.") : tr("Aucune action pour le moment.", "No actions yet.")}</p>}
      </div>
    </div>
  );
}
