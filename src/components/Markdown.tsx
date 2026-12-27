import { Check, Copy } from "lucide-react";
import { memo, useRef, useState, type ReactNode } from "react";
import ReactMarkdown from "react-markdown";
import rehypeHighlight from "rehype-highlight";
import remarkGfm from "remark-gfm";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import { tr } from "../services/i18n";

function CodeBlock({ children }: { children?: ReactNode }) {
  const ref = useRef<HTMLPreElement>(null);
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    await navigator.clipboard.writeText(ref.current?.innerText ?? "");
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };
  return (
    <div className="group/code relative">
      <pre ref={ref} className="overflow-x-auto rounded-xl border border-line bg-panel p-4 font-mono text-[12.5px] leading-relaxed">
        {children}
      </pre>
      <button
        type="button"
        onClick={() => copy().catch(useApp.getState().fail)}
        aria-label={tr("Copier le code", "Copy code")}
        className="absolute right-2 top-2 grid size-8 place-items-center rounded-lg border border-line bg-raised text-muted opacity-0 transition hover:text-ink focus-visible:opacity-100 group-hover/code:opacity-100"
      >
        {copied ? <Check size={15} /> : <Copy size={15} />}
      </button>
    </div>
  );
}

export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <div className="prose selectable">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[[rehypeHighlight, { detect: false }]]}
        components={{
          pre: ({ children }) => <CodeBlock>{children}</CodeBlock>,
          a: ({ href, children }) => (
            <a
              href={href}
              title={href}
              onClick={(e) => {
                e.preventDefault();
                if (href) api.openLink(href).catch(useApp.getState().fail);
              }}
            >
              {children}
            </a>
          ),
          // Une image distante permettrait à une réponse piégée d'envoyer des données : seul le texte est montré.
          img: ({ alt, src }) => <span className="text-muted">[image : {alt || String(src ?? "")}]</span>,
        }}
      >
        {text}
      </ReactMarkdown>
    </div>
  );
});
