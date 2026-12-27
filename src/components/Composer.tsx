import { ArrowUp, FolderOpen, Square, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useApp } from "../hooks/useApp";
import { ModelPicker } from "./ModelPicker";
import { folderName } from "./ui";
import { tr } from "../services/i18n";

export const shortcuts = [
  { key: tr("analyser", "analyze"), text: tr("Analyse mon projet et présente sa structure, ses points faibles et les bugs probables.", "Analyze my project and present its structure, its weak points and the likely bugs."), hint: tr("Comprendre un projet", "Understand a project") },
  { key: tr("corriger", "fix"), text: tr("Trouve les bugs de mon projet, propose un plan de correction, applique-le puis lance les tests.", "Find the bugs in my project, propose a plan to fix them, apply it, then run the tests."), hint: tr("Chercher et corriger les bugs", "Find and fix bugs") },
  { key: tr("tester", "test"), text: tr("Lance les tests du projet et explique chaque échec.", "Run the project's tests and explain each failure."), hint: tr("Lancer les tests", "Run the tests") },
  { key: tr("creer", "create"), text: tr("Crée un nouveau projet : ", "Create a new project: "), hint: tr("Démarrer un projet", "Start a project") },
  { key: tr("chercher", "search"), text: tr("Recherche sur le web et résume avec les sources : ", "Search the web and summarize with sources: "), hint: tr("Recherche web", "Web search") },
  { key: tr("taches", "tasks"), text: tr("Montre les tâches du projet et propose la prochaine à traiter.", "Show the project's tasks and suggest the next one to work on."), hint: tr("Tâches du projet", "Project tasks") },
];

const drafts = new Map<string, string>();

export function Composer({ text, setText }: { text: string; setText: (t: string) => void }) {
  const { boot, session, currentId, draftWorkspace, send, stop, chooseFolder, clearFolder } = useApp();
  const area = useRef<HTMLTextAreaElement>(null);
  const [active, setActive] = useState(0);
  const [stopping, setStopping] = useState(false);
  const running = session?.running ?? false;
  const workspace = currentId ? (session?.conversation.workspace ?? null) : draftWorkspace;
  const slash = /^\/(\S*)$/.exec(text);
  const menu = slash ? shortcuts.filter((s) => s.key.startsWith(slash[1].toLowerCase())) : [];
  const slot = currentId ?? "nouveau";
  const loadedSlot = useRef(slot);

  // Chaque conversation garde son brouillon.
  useEffect(() => {
    if (loadedSlot.current !== slot) {
      loadedSlot.current = slot;
      setText(drafts.get(slot) ?? "");
    }
    area.current?.focus();
  }, [slot, setText]);
  useEffect(() => {
    if (loadedSlot.current === slot) drafts.set(slot, text);
  }, [slot, text]);
  useEffect(() => setActive(0), [slash?.[1]]);
  useEffect(() => {
    if (!running) setStopping(false);
  }, [running]);

  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 220)}px`;
  }, [text]);

  const submit = async () => {
    const value = text.trim();
    if (!value || running) return;
    setText("");
    drafts.set(slot, "");
    if (!(await send(value))) setText(value);
  };
  const pick = (i: number) => {
    setText(menu[i].text);
    area.current?.focus();
  };

  return (
    <div className="relative">
      {menu.length > 0 && (
        <div role="listbox" aria-label={tr("Raccourcis", "Shortcuts")} className="absolute inset-x-0 bottom-full z-30 mb-2 overflow-hidden rounded-xl border border-line bg-raised p-1.5 shadow-2xl">
          {menu.map((s, i) => (
            <button
              key={s.key}
              type="button"
              role="option"
              aria-selected={i === active}
              onMouseEnter={() => setActive(i)}
              onClick={() => pick(i)}
              className={`flex w-full gap-3 rounded-lg px-3 py-1.5 text-left ${i === active ? "bg-line/70" : ""}`}
            >
              <span className="w-24 font-mono text-[13px] text-accent">/{s.key}</span>
              <span className="text-muted">{s.hint}</span>
            </button>
          ))}
        </div>
      )}
      <div className="rounded-2xl border border-line bg-panel transition focus-within:border-muted/60">
        <textarea
          ref={area}
          rows={1}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (menu.length) {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                setActive((active + (e.key === "ArrowDown" ? 1 : menu.length - 1)) % menu.length);
                return;
              }
              if (e.key === "Enter" || e.key === "Tab") {
                e.preventDefault();
                pick(active);
                return;
              }
              if (e.key === "Escape") return setText("");
            }
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void submit();
            }
          }}
          placeholder={running ? tr("MOCHI travaille. Préparez la suite ici.", "MOCHI is working. Prepare what comes next here.") : tr("Votre demande, ou / pour les raccourcis", "Your request, or / for shortcuts")}
          aria-label={tr("Message pour MOCHI", "Message for MOCHI")}
          className="block w-full resize-none bg-transparent px-4 pb-1 pt-3.5 text-[15px] placeholder:text-muted/80 focus:outline-none"
        />
        <div className="flex items-center gap-1 p-2">
          <button
            type="button"
            disabled={running}
            onClick={() => void chooseFolder()}
            title={workspace ?? tr("Dossier que MOCHI peut lire et modifier", "Folder that MOCHI can read and modify")}
            className="flex h-8 min-w-0 items-center gap-2 rounded-lg px-2.5 text-[13px] text-muted transition hover:bg-raised hover:text-ink disabled:opacity-50"
          >
            <FolderOpen size={15} className={`shrink-0 ${workspace ? "text-accent" : ""}`} />
            <span className="truncate">{workspace ? folderName(workspace) : tr("Choisir un dossier", "Choose a folder")}</span>
          </button>
          {workspace && !running && (
            <button type="button" aria-label={tr("Retirer le dossier", "Remove folder")} onClick={() => void clearFolder()} className="grid size-6 place-items-center rounded-md text-muted hover:bg-raised hover:text-ink">
              <X size={13} />
            </button>
          )}
          <ModelPicker provider={boot!.settings.provider} up className="ml-auto max-w-56" />
          {running ? (
            <button
              type="button"
              aria-label={tr("Arrêter la tâche", "Stop the task")}
              title={tr("Arrêter la tâche", "Stop the task")}
              disabled={stopping}
              onClick={() => {
                setStopping(true);
                void stop();
              }}
              className="grid size-9 shrink-0 place-items-center rounded-xl bg-danger text-bg transition hover:brightness-110 disabled:opacity-50"
            >
              <Square size={14} fill="currentColor" />
            </button>
          ) : (
            <button
              type="button"
              aria-label={tr("Envoyer", "Send")}
              title={tr("Envoyer", "Send")}
              disabled={!text.trim()}
              onClick={() => void submit()}
              className="grid size-9 shrink-0 place-items-center rounded-xl bg-accent text-accent-ink transition hover:brightness-110 disabled:bg-raised disabled:text-muted"
            >
              <ArrowUp size={18} />
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
