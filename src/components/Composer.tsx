import { ArrowUp, FolderOpen, ImagePlus, Square, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useApp } from "../hooks/useApp";
import { ModelPicker } from "./ModelPicker";
import { folderName } from "./ui";
import { tr } from "../services/i18n";
import { MAX_PICTURES, pictureUrl, toPicture } from "../services/image";
import type { Picture } from "../services/types";

export const shortcuts = [
  { key: tr("analyser", "analyze"), text: tr("Analyse mon projet et présente sa structure, ses points faibles et les bugs probables.", "Analyze my project and present its structure, its weak points and the likely bugs."), hint: tr("Comprendre un projet", "Understand a project") },
  { key: tr("corriger", "fix"), text: tr("Trouve les bugs de mon projet, propose un plan de correction, applique-le puis lance les tests.", "Find the bugs in my project, propose a plan to fix them, apply it, then run the tests."), hint: tr("Chercher et corriger les bugs", "Find and fix bugs") },
  { key: tr("tester", "test"), text: tr("Lance les tests du projet et explique chaque échec.", "Run the project's tests and explain each failure."), hint: tr("Lancer les tests", "Run the tests") },
  { key: tr("creer", "create"), text: tr("Crée un nouveau projet : ", "Create a new project: "), hint: tr("Démarrer un projet", "Start a project") },
  { key: tr("chercher", "search"), text: tr("Recherche sur le web et résume avec les sources : ", "Search the web and summarize with sources: "), hint: tr("Recherche web", "Web search") },
  { key: tr("taches", "tasks"), text: tr("Montre les tâches du projet et propose la prochaine à traiter.", "Show the project's tasks and suggest the next one to work on."), hint: tr("Tâches du projet", "Project tasks") },
];

const drafts = new Map<string, string>();
const pictures = (list: DataTransfer | null) => [...(list?.files ?? [])].filter((f) => f.type.startsWith("image/"));

export function Composer({ text, setText }: { text: string; setText: (t: string) => void }) {
  const { boot, session, currentId, draftWorkspace, send, stop, chooseFolder, clearFolder, fail } = useApp();
  const area = useRef<HTMLTextAreaElement>(null);
  const picker = useRef<HTMLInputElement>(null);
  const [images, setImages] = useState<Picture[]>([]);
  const [over, setOver] = useState(false);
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
      setImages([]);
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

  const attach = async (files: File[]) => {
    if (!files.length) return;
    if (images.length + files.length > MAX_PICTURES) return fail(tr(`${MAX_PICTURES} images au plus par message.`, `${MAX_PICTURES} images at most per message.`));
    try {
      const added = await Promise.all(files.map(toPicture));
      setImages((list) => [...list, ...added].slice(0, MAX_PICTURES));
    } catch (e) {
      fail(e);
    }
  };
  const empty = !text.trim() && !images.length;
  const submit = async () => {
    if (empty || running) return;
    const [value, sent] = [text.trim(), images];
    setText("");
    setImages([]);
    drafts.set(slot, "");
    if (!(await send(value, sent))) {
      setText(value);
      setImages(sent);
    }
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
      <div
        className={`rounded-2xl border bg-panel transition focus-within:border-muted/60 ${over ? "border-accent" : "border-line"}`}
        onDragOver={(e) => {
          if (!e.dataTransfer.types.includes("Files")) return;
          e.preventDefault();
          setOver(true);
        }}
        onDragLeave={() => setOver(false)}
        onDrop={(e) => {
          e.preventDefault();
          setOver(false);
          void attach(pictures(e.dataTransfer));
        }}
      >
        {images.length > 0 && (
          <ul aria-label={tr("Images jointes", "Attached images")} className="flex flex-wrap gap-2 px-4 pt-3.5">
            {images.map((p, i) => (
              <li key={i} className="relative">
                <img src={pictureUrl(p)} alt={tr(`Image jointe ${i + 1}`, `Attached image ${i + 1}`)} className="size-16 rounded-lg border border-line object-cover" />
                <button type="button" aria-label={tr(`Retirer l'image ${i + 1}`, `Remove image ${i + 1}`)} onClick={() => setImages(images.filter((_, j) => j !== i))} className="absolute -right-1.5 -top-1.5 grid size-5 place-items-center rounded-full border border-line bg-raised text-muted hover:text-ink">
                  <X size={11} />
                </button>
              </li>
            ))}
          </ul>
        )}
        <textarea
          ref={area}
          rows={1}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onPaste={(e) => {
            const files = pictures(e.clipboardData);
            // Du texte copié depuis un tableur arrive aussi avec une image : le texte l'emporte.
            if (!files.length || e.clipboardData.getData("text/plain")) return;
            e.preventDefault();
            void attach(files);
          }}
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
          <input
            ref={picker}
            type="file"
            accept="image/*"
            multiple
            hidden
            onChange={(e) => {
              void attach([...(e.target.files ?? [])]);
              e.target.value = "";
            }}
          />
          <button type="button" aria-label={tr("Joindre une image", "Attach an image")} title={tr("Joindre une image. Vous pouvez aussi la coller ou la glisser ici.", "Attach an image. You can also paste it or drop it here.")} onClick={() => picker.current?.click()} className="grid size-8 shrink-0 place-items-center rounded-lg text-muted transition hover:bg-raised hover:text-ink">
            <ImagePlus size={16} />
          </button>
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
          <ModelPicker provider={boot!.settings.provider} all up className="ml-auto max-w-56" />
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
              disabled={empty}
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
