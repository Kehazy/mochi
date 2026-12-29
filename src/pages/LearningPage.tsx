import { Check, FileText, LoaderCircle, Plus, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Button, IconButton, Row, Switch, when } from "../components/ui";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import { tr } from "../services/i18n";
import type { Learning, Proposal, Review } from "../services/types";

const outcomes: Record<string, string> = {
  completed: tr("Terminée", "Completed"),
  failed: tr("Échouée", "Failed"),
  limit: tr("Limite atteinte", "Limit reached"),
  interrupted: tr("Interrompue", "Interrupted"),
};

function Suggestion({ p, decide }: { p: Proposal; decide: (accept: boolean, content: string) => Promise<unknown> }) {
  const [content, setContent] = useState(p.content);
  const [busy, setBusy] = useState(false);
  const answer = (accept: boolean) => {
    setBusy(true);
    void decide(accept, content).finally(() => setBusy(false));
  };
  return (
    <li className="rounded-2xl border border-warn/50 bg-panel p-4">
      <p className="text-[13px] text-muted">
        {p.kind === "rule" ? tr("Nouvelle façon de travailler", "New way of working") : p.workspace ? tr("Leçon, pour ce projet", "Lesson, for this project") : tr("Leçon", "Lesson")}
        {p.origin && ` · ${p.origin}`}
      </p>
      <textarea value={content} onChange={(e) => setContent(e.target.value)} aria-label={tr("Texte de la proposition", "Suggestion text")} rows={2} maxLength={1000} className="mt-2 w-full resize-y rounded-lg border border-line bg-bg px-3 py-2 focus:border-accent focus:outline-none" />
      {p.reason && <p className="mt-1 text-[13px] text-muted">{p.reason}</p>}
      <div className="mt-3 flex justify-end gap-2">
        <Button tone="danger" disabled={busy} onClick={() => answer(false)}><X size={15} /> {tr("Refuser", "Refuse")}</Button>
        <Button tone="primary" disabled={busy || !content.trim()} onClick={() => answer(true)}><Check size={15} /> {tr("Retenir", "Keep")}</Button>
      </div>
    </li>
  );
}

function Report({ r, remove }: { r: Review; remove: () => void }) {
  const lines = [...r.went_well.map((text) => ({ text, ok: true })), ...r.went_wrong.map((text) => ({ text, ok: false }))];
  return (
    <li className="flex items-start gap-3 py-4">
      <div className="min-w-0 flex-1">
        <p className="truncate font-medium">{r.title}</p>
        <p className="text-[13px] text-muted">
          {r.source === "mission" ? tr("Mission", "Mission") : tr("Tâche", "Task")}, {(outcomes[r.outcome] ?? r.outcome).toLowerCase()} · {when(r.created_at)} · {tr(`${r.tokens} jetons`, `${r.tokens} tokens`)}
        </p>
        <ul className="selectable mt-2 space-y-1">
          {lines.map((l) => (
            <li key={l.text} className="flex gap-2">
              {l.ok ? <Check size={15} className="mt-1 shrink-0 text-ok" aria-label={tr("Réussi", "Went well")} /> : <X size={15} className="mt-1 shrink-0 text-danger" aria-label={tr("À améliorer", "To improve")} />}
              <span className="min-w-0 break-words">{l.text}</span>
            </li>
          ))}
        </ul>
      </div>
      <IconButton label={tr("Supprimer ce bilan", "Delete this review")} onClick={remove}><Trash2 size={15} /></IconButton>
    </li>
  );
}

export function LearningPage() {
  const { boot, saveSettings, fail, show, learned, refreshLearning } = useApp();
  const [data, setData] = useState<Learning | null>(null);
  const [studying, setStudying] = useState(false);
  const load = useCallback(() => void api.learning().then(setData, fail), [fail]);
  // `learned` change quand un bilan se termine pendant que la page est ouverte.
  useEffect(load, [load, learned]);
  const act = (p: Promise<unknown>) =>
    p.catch(fail).finally(() => {
      load();
      void refreshLearning();
    });
  const study = async () => {
    setStudying(true);
    await act(api.pickDocuments().then((failed) => failed.length && fail(failed.join(" "))));
    setStudying(false);
  };
  const { settings } = boot!;
  const active = settings.memory_enabled && settings.plugins.memory?.enabled !== false;
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-3xl px-8 py-10">
        <h1 className="text-2xl font-semibold tracking-tight">{tr("Apprentissage", "Learning")}</h1>
        <p className="mt-1 text-muted">{tr("Ce que MOCHI retient de son travail. Il propose, vous décidez.", "What MOCHI keeps from its work. It suggests, you decide.")}</p>
        {!active && (
          <p className="mt-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-line px-4 py-3">
            {tr("La mémoire est désactivée : MOCHI n'apprend rien.", "Memory is off: MOCHI learns nothing.")}
            <Button onClick={() => show("settings", "memory")}>{tr("Ouvrir les réglages", "Open settings")}</Button>
          </p>
        )}

        <h2 className="mt-10 text-lg font-semibold">{tr("À valider", "To approve")}</h2>
        {data?.proposals.length ? (
          <ul className="mt-3 space-y-3">{data.proposals.map((p) => <Suggestion key={p.id} p={p} decide={(accept, content) => act(api.decideProposal(p.id, accept, content))} />)}</ul>
        ) : (
          <p className="mt-2 text-muted">{tr("Aucune proposition. Rien ne s'applique avant votre accord.", "No suggestions. Nothing applies before you approve it.")}</p>
        )}
        <p className="mt-3 text-[13px] text-muted">
          {tr("Ce que vous retenez se modifie dans", "What you keep can be edited in")}{" "}
          <button type="button" className="underline underline-offset-2 hover:text-ink" onClick={() => show("settings", "memory")}>{tr("Paramètres > Mémoire", "Settings > Memory")}</button>.
        </p>

        <div className="mt-10 flex items-center justify-between gap-4">
          <h2 className="text-lg font-semibold">Documents</h2>
          <Button disabled={studying} onClick={() => void study()}>{studying ? <LoaderCircle size={15} className="animate-spin" /> : <Plus size={15} />} {tr("Étudier un document", "Study a document")}</Button>
        </div>
        {data?.documents.length ? (
          <ul className="mt-3 divide-y divide-line">
            {data.documents.map((d) => (
              <li key={d.id} className="flex items-center gap-3 py-2.5">
                <FileText size={16} className="shrink-0 text-muted" />
                <span className="min-w-0 flex-1 truncate" title={d.source}>{d.title}</span>
                <span className="text-[13px] text-muted">{when(d.created_at)}</span>
                <IconButton label={tr(`Oublier ${d.title}`, `Forget ${d.title}`)} onClick={() => void act(api.deleteDocument(d.id))}><Trash2 size={15} /></IconButton>
              </li>
            ))}
          </ul>
        ) : (
          <p className="mt-2 text-muted">{tr("Aucun document. MOCHI lit les PDF, les .docx et les fichiers texte, puis y cherche ses réponses. Seuls les passages utiles sont envoyés à votre modèle.", "No documents. MOCHI reads PDF, .docx and text files, then searches them for its answers. Only the useful passages are sent to your model.")}</p>
        )}

        <h2 className="mt-10 text-lg font-semibold">{tr("Bilans", "Reviews")}</h2>
        <Row title={tr("Faire un bilan", "Review the work")} hint={tr("Après une mission, ou une tâche qui a rencontré des difficultés. Chaque bilan est une requête de plus à votre modèle.", "After a mission, or a task that ran into difficulties. Each review is one more request to your model.")}>
          <Switch checked={settings.self_review} label={tr("Faire un bilan", "Review the work")} onChange={(self_review) => void saveSettings({ self_review })} />
        </Row>
        {data?.reviews.length ? (
          <ul className="divide-y divide-line">{data.reviews.map((r) => <Report key={r.id} r={r} remove={() => void act(api.deleteReview(r.id))} />)}</ul>
        ) : (
          <p className="mt-4 text-muted">{tr("Aucun bilan pour le moment.", "No reviews yet.")}</p>
        )}
      </div>
    </div>
  );
}
