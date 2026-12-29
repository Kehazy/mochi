import { KeyRound, PanelRight } from "lucide-react";
import { AnimatePresence } from "motion/react";
import { useEffect, useState } from "react";
import { AddKey } from "../components/AddKey";
import { ApprovalCard } from "../components/ApprovalCard";
import { Composer, shortcuts } from "../components/Composer";
import { MessageList, moodOf } from "../components/MessageList";
import { Mochi } from "../components/Mochi";
import { TaskPanel } from "../components/TaskPanel";
import { Button, IconButton } from "../components/ui";
import { useApp } from "../hooks/useApp";
import { tr } from "../services/i18n";

function Welcome({ pick }: { pick: (t: string) => void }) {
  const { boot, show } = useApp();
  const { provider, models } = boot!.settings;
  const info = boot!.providers.find((p) => p.id === provider)!;
  const missingKey = info.needs_key && !boot!.secrets[`provider:${provider}`];
  return (
    <div className="grid min-h-0 flex-1 place-items-center overflow-y-auto px-6 py-8">
      <div className="w-full max-w-xl">
        <Mochi size={92} />
        <h1 className="mt-6 text-3xl font-semibold tracking-tight">{tr("Que faut-il faire ?", "What needs doing?")}</h1>
        {missingKey || !models[provider] ? (
          <div className="mt-5 rounded-2xl border border-line bg-panel p-5">
            <p className="mb-3">{missingKey ? boot!.os === "Windows"
              ? tr("Pour commencer, collez la clé de votre fournisseur d'IA. Sans clé, choisissez Mochi Brain dans la liste des modèles, sous le message.", "To get started, paste the key from your AI provider. Without a key, choose Mochi Brain in the model list, below the message.")
              : tr("Pour commencer, collez la clé de votre fournisseur d'IA. Ollama fonctionne sans clé, sur votre machine.", "To get started, paste the key from your AI provider. Ollama works without a key, on your own machine.") : tr(`Choisissez un modèle ${info.name} pour commencer.`, `Choose a model from ${info.name} to get started.`)}</p>
            {missingKey && <AddKey />}
            <Button tone={missingKey ? "plain" : "primary"} className="mt-4" onClick={() => show("settings", "models")}><KeyRound size={16} /> {tr("Configurer un modèle", "Set up a model")}</Button>
          </div>
        ) : (
          <>
            <p className="mt-2 text-muted">{tr("Choisissez un dossier, décrivez le résultat voulu. Par défaut, MOCHI demande avant de modifier un fichier ou de lancer une commande.", "Choose a folder, then describe the result you want. By default, MOCHI asks before modifying a file or running a command.")}</p>
            <ul className="mt-6 divide-y divide-line border-y border-line">
              {shortcuts.slice(0, 5).map((s) => (
                <li key={s.key}>
                  <button type="button" onClick={() => pick(s.text)} className="flex w-full items-baseline gap-4 py-2.5 text-left text-muted transition hover:text-ink">
                    <span className="flex-1">{s.hint}</span>
                    <span className="font-mono text-[13px]">/{s.key}</span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </div>
  );
}

export function ChatPage() {
  const { currentId, session } = useApp();
  const [text, setText] = useState("");
  const [panel, setPanel] = useState(() => window.innerWidth >= 1100);
  // Le suivi se replie quand la fenêtre devient étroite, pour laisser la place à la discussion.
  useEffect(() => {
    const wide = window.matchMedia("(min-width: 1100px)");
    const follow = () => setPanel(wide.matches);
    wide.addEventListener("change", follow);
    return () => wide.removeEventListener("change", follow);
  }, []);
  const approval = session?.approvals[0];
  return (
    <div className="flex h-full">
      <div className="flex min-w-0 flex-1 flex-col">
        {session && (
          <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line pl-6 pr-3">
            <h1 className="min-w-0 flex-1 truncate font-medium">{session.conversation.title}</h1>
            <Mochi mood={moodOf(session)} size={24} />
            <IconButton label={panel ? tr("Masquer le suivi", "Hide progress") : tr("Afficher le suivi", "Show progress")} aria-pressed={panel} onClick={() => setPanel(!panel)}>
              <PanelRight size={17} />
            </IconButton>
          </header>
        )}
        {session ? <MessageList key={session.conversation.id} session={session} /> : currentId ? <div className="flex-1" /> : <Welcome pick={setText} />}
        <div className="mx-auto w-full max-w-3xl space-y-3 px-6 pb-5">
          <AnimatePresence mode="popLayout">{approval && <ApprovalCard key={approval.id} approval={approval} />}</AnimatePresence>
          <Composer text={text} setText={setText} />
        </div>
      </div>
      {session && panel && (
        <div className="w-72 shrink-0 border-l border-line bg-panel xl:w-80">
          <TaskPanel session={session} />
        </div>
      )}
    </div>
  );
}
