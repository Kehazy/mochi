import { tr } from "../services/i18n";
import type { Preview as PreviewData } from "../services/types";

const box = "selectable max-h-72 overflow-auto rounded-lg border border-line bg-bg font-mono text-[12.5px] leading-relaxed";

export function Diff({ text }: { text: string }) {
  const lines = text.trimEnd().split("\n").filter((l, i) => !(i < 2 && /^(---|\+\+\+) /.test(l)) && !l.startsWith("\\ No newline"));
  return (
    <div className={box}>
      <div className="w-max min-w-full py-2">
        {lines.map((l, i) => (
          <div
            key={i}
            className={`whitespace-pre px-3 ${l.startsWith("+") ? "bg-ok/12 text-ok" : l.startsWith("-") ? "bg-danger/12 text-danger" : l.startsWith("@@") ? "text-muted" : ""}`}
          >
            {l || " "}
          </div>
        ))}
      </div>
    </div>
  );
}

export function PreviewView({ preview }: { preview: PreviewData }) {
  switch (preview.kind) {
    case "none":
      return null;
    case "diff":
      return (
        <div>
          <div className="mb-1.5 flex gap-3 font-mono text-[12.5px]">
            <span className="selectable min-w-0 truncate">{preview.path}</span>
            <span className="text-ok">+{preview.added}</span>
            <span className="text-danger">−{preview.removed}</span>
          </div>
          <Diff text={preview.diff} />
        </div>
      );
    case "command":
      return (
        <div>
          <pre className={`${box} whitespace-pre-wrap break-all p-3`}>{preview.command}</pre>
          <div className="selectable mt-1.5 truncate text-[12.5px] text-muted">{tr("Dans", "In")} {preview.cwd}</div>
        </div>
      );
    case "http":
      return (
        <pre className={`${box} whitespace-pre-wrap break-all p-3`}>
          {preview.method} {preview.url}
          {preview.body && `\n\n${preview.body}`}
        </pre>
      );
    case "text":
      return <pre className={`${box} whitespace-pre-wrap break-all p-3`}>{preview.text}</pre>;
  }
}
