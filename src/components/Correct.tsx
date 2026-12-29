import { Check, PencilLine } from "lucide-react";
import { useState } from "react";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import { tr } from "../services/i18n";
import { Button, Input } from "./ui";

/** Correction écrite par l'utilisateur sous une réponse : retenue telle quelle, sans autre accord. */
export function Correct() {
  const { send, fail } = useApp();
  const [state, setState] = useState<"closed" | "open" | "saved">("closed");
  const [text, setText] = useState("");
  const save = async (redo: boolean) => {
    try {
      await api.addMemory("correction", text);
    } catch (e) {
      return fail(e);
    }
    setState("saved");
    if (redo) await send(tr(`Correction : ${text.trim()} Refais-le en en tenant compte.`, `Correction: ${text.trim()} Do it again with this in mind.`));
  };
  if (state === "saved") return <p role="status" className="flex items-center gap-2 text-[13px] text-ok"><Check size={14} /> {tr("Correction retenue. MOCHI s'en servira désormais.", "Correction kept. MOCHI will use it from now on.")}</p>;
  if (state === "closed") {
    return (
      <button type="button" className="flex items-center gap-1.5 rounded-lg py-1 text-[13px] text-muted transition hover:text-ink" onClick={() => setState("open")}>
        <PencilLine size={14} /> {tr("Corriger MOCHI", "Correct MOCHI")}
      </button>
    );
  }
  return (
    <form className="flex flex-wrap items-center gap-2 rounded-xl border border-line p-3" onSubmit={(e) => { e.preventDefault(); if (text.trim()) void save(false); }}>
      <Input autoFocus className="min-w-64 flex-1" maxLength={1000} value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setState("closed")} placeholder={tr("Ce qu'il fallait faire, par exemple : toujours vouvoyer les clients", "What it should do, for example: always be formal with clients")} aria-label={tr("Correction à retenir", "Correction to keep")} />
      <Button type="submit" disabled={!text.trim()}>{tr("Retenir", "Keep")}</Button>
      <Button tone="primary" disabled={!text.trim()} onClick={() => void save(true)}>{tr("Retenir et refaire", "Keep and redo")}</Button>
    </form>
  );
}
