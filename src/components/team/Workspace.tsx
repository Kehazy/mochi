import { FileText, History, RotateCcw } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useApp } from "../../hooks/useApp";
import { useTeam } from "../../hooks/useTeam";
import { api } from "../../services/api";
import type { MissionState } from "../../services/mission";
import type { FileVersion } from "../../services/types";
import { Markdown } from "../Markdown";
import { Button, Select, when } from "../ui";
import { tr } from "../../services/i18n";

const kinds = { report: tr("rapport", "report"), note: "note", code: "code", design: tr("maquette", "design") };
type Selection = { type: "doc" | "file"; name: string };

export function Workspace({ s }: { s: MissionState }) {
  const fail = useApp((x) => x.fail);
  const { attempt, open } = useTeam();
  const files = useMemo(() => {
    const map = new Map<string, FileVersion[]>();
    for (const f of s.files) map.set(f.path, [...(map.get(f.path) ?? []), f]);
    return map;
  }, [s.files]);
  const [sel, setSel] = useState<Selection | null>(null);
  const [version, setVersion] = useState<number | null>(null);
  const [content, setContent] = useState<string | null>("");
  const [ask, setAsk] = useState(false);
  const doc = sel?.type === "doc" ? s.artifacts.find((a) => a.name === sel.name) : undefined;
  const history = sel?.type === "file" ? (files.get(sel.name) ?? []) : [];
  const latest = doc?.version ?? history.at(-1)?.version ?? 0;
  const v = version ?? latest;

  useEffect(() => {
    if (!sel) return;
    let alive = true;
    const load = sel.type === "doc" ? api.artifact(s.mission.id, sel.name, v).then((a) => a.content) : api.fileVersion(s.mission.id, sel.name, v);
    load.then((c) => alive && setContent(c), fail);
    return () => {
      alive = false;
    };
  }, [sel, v, s.mission.id, fail]);

  const pick = (type: Selection["type"], name: string) => {
    setSel({ type, name });
    setVersion(null);
    setContent("");
    setAsk(false);
  };
  const row = (type: Selection["type"], name: string) =>
    `flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left transition ${sel?.type === type && sel.name === name ? "bg-raised" : "text-muted hover:bg-raised/60 hover:text-ink"}`;

  return (
    <div className="flex h-full min-h-0">
      <div className="w-60 shrink-0 space-y-6 overflow-y-auto border-r border-line px-3 py-5">
        <section>
          <h2 className="mb-1.5 px-2.5 font-semibold">{tr("Documents partagés", "Shared documents")}</h2>
          {s.artifacts.map((a) => (
            <button key={a.name} type="button" className={row("doc", a.name)} onClick={() => pick("doc", a.name)}>
              <FileText size={15} className="shrink-0" />
              <span className="min-w-0 flex-1">
                <span className="block truncate" title={a.name}>{a.name}</span>
                <span className="block truncate text-xs text-muted">{kinds[a.kind]} {tr("de", "by")} {a.author}</span>
              </span>
            </button>
          ))}
          {!s.artifacts.length && <p className="px-2.5 text-[13px] text-muted">{tr("Aucun document pour le moment.", "No documents yet.")}</p>}
        </section>
        <section>
          <h2 className="mb-1.5 px-2.5 font-semibold">{tr("Fichiers modifiés", "Modified files")}</h2>
          {[...files].map(([path, list]) => (
            <button key={path} type="button" className={row("file", path)} onClick={() => pick("file", path)}>
              <History size={15} className="shrink-0" />
              <span className="min-w-0 flex-1">
                <span className="block truncate font-mono text-[12.5px]" title={path}>{path}</span>
                <span className="block truncate text-xs text-muted">{list.at(-1)!.author}, version {list.at(-1)!.version}</span>
              </span>
            </button>
          ))}
          <p className="mt-2 px-2.5 text-[13px] text-muted">{files.size ? "" : tr("Aucun fichier. ", "No files. ")}{tr("Les changements faits par une commande n'apparaissent pas ici.", "Changes made by a command do not appear here.")}</p>
        </section>
      </div>
      {sel ? (
        <div className="flex min-w-0 flex-1 flex-col">
          <header className="flex flex-wrap items-center gap-3 border-b border-line px-6 py-3">
            <Select
              value={v}
              aria-label="Version"
              className="max-w-80"
              onChange={(e) => {
                setVersion(Number(e.target.value));
                setAsk(false);
              }}
            >
              {doc
                ? Array.from({ length: doc.version }, (_, i) => doc.version - i).map((n) => <option key={n} value={n}>Version {n}</option>)
                : history.toReversed().map((f) => <option key={f.version} value={f.version}>{f.version ? `Version ${f.version}, ${f.author}` : tr("Avant la mission", "Before the mission")}, {when(f.created_at)}</option>)}
            </Select>
            {sel.type === "file" && v !== latest && !s.running && !ask && <Button onClick={() => setAsk(true)}><RotateCcw size={15} /> {tr("Restaurer cette version", "Restore this version")}</Button>}
            {ask && (
              <>
                <span className="text-[13px]">{content === null ? tr("Le fichier ira à la corbeille.", "The file will go to the recycle bin.") : tr("Le fichier actuel sera remplacé.", "The current file will be replaced.")}</span>
                <Button
                  tone="danger"
                  onClick={() =>
                    void attempt(async () => {
                      await api.restoreFile(s.mission.id, sel.name, v);
                      await open(s.mission.id);
                    })
                  }
                >
                  {tr("Confirmer", "Confirm")}
                </Button>
                <Button onClick={() => setAsk(false)}>{tr("Annuler", "Cancel")}</Button>
              </>
            )}
          </header>
          <div className="min-h-0 flex-1 overflow-auto px-6 py-5">
            {history.length > 0 && history[0].version > 0 && (
              <p className="mb-4 text-[13px] text-warn">{tr("L'original n'a pas été conservé : fichier binaire, secret ou de plus de 1 Mo.", "The original was not kept: binary, secret or larger than 1 MB.")}</p>
            )}
            {content === null ? (
              <p className="text-muted">{tr("Dans cette version, le fichier n'existe pas.", "In this version, the file does not exist.")}</p>
            ) : doc && doc.kind !== "code" ? (
              <div className="max-w-3xl"><Markdown text={content} /></div>
            ) : (
              <pre className="selectable font-mono text-[12.5px] leading-relaxed">{content}</pre>
            )}
          </div>
        </div>
      ) : (
        <p className="m-auto max-w-xs px-6 text-center text-muted">{tr("Choisissez un document ou un fichier pour voir son contenu et ses versions.", "Choose a document or file to see its content and versions.")}</p>
      )}
    </div>
  );
}
