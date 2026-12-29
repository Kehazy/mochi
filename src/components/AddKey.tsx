import { LoaderCircle } from "lucide-react";
import { useState } from "react";
import { useApp } from "../hooks/useApp";
import { tr } from "../services/i18n";
import { Button, Input } from "./ui";

/** Une seule case pour toutes les clés : MOCHI reconnaît le fournisseur et charge ses modèles. */
export function AddKey() {
  const addKey = useApp((s) => s.addKey);
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        if (!value.trim() || busy) return;
        setBusy(true);
        if (await addKey(value)) setValue("");
        setBusy(false);
      }}
    >
      <div className="flex gap-2">
        <Input type="password" value={value} onChange={(e) => setValue(e.target.value)} placeholder={tr("Collez votre clé API", "Paste your API key")} aria-label={tr("Votre clé API", "Your API key")} />
        <Button type="submit" tone="primary" disabled={!value.trim() || busy}>
          {busy && <LoaderCircle size={15} className="animate-spin" />} {tr("Utiliser cette clé", "Use this key")}
        </Button>
      </div>
      <p className="mt-2 text-[13px] text-muted">{tr("Anthropic, OpenAI, xAI, OpenRouter ou Groq : MOCHI reconnaît la clé, choisit ce fournisseur et charge ses modèles.", "Anthropic, OpenAI, xAI, OpenRouter or Groq: MOCHI recognizes the key, picks that provider and loads its models.")}</p>
    </form>
  );
}
