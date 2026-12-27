import type { ButtonHTMLAttributes, InputHTMLAttributes, ReactNode, SelectHTMLAttributes } from "react";
import { locale, tr } from "../services/i18n";

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { tone?: "primary" | "plain" | "danger" };

const tones = {
  primary: "bg-accent text-accent-ink hover:brightness-110",
  plain: "border border-line bg-raised hover:border-muted/60",
  danger: "border border-danger/50 text-danger hover:bg-danger/10",
};

export function Button({ tone = "plain", className = "", ...props }: ButtonProps) {
  return (
    <button
      type="button"
      className={`inline-flex h-9 items-center justify-center gap-2 whitespace-nowrap rounded-lg px-3.5 font-medium transition disabled:cursor-not-allowed disabled:opacity-45 ${tones[tone]} ${className}`}
      {...props}
    />
  );
}

export function IconButton({ label, className = "", ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`grid size-8 shrink-0 place-items-center rounded-lg text-muted transition hover:bg-raised hover:text-ink disabled:opacity-40 ${className}`}
      {...props}
    />
  );
}

const field =
  "h-9 w-full rounded-lg border border-line bg-bg px-3 text-ink placeholder:text-muted/80 transition focus:border-accent focus:outline-none disabled:opacity-50";

export function Input({ className = "", ...props }: InputHTMLAttributes<HTMLInputElement>) {
  return <input spellCheck={false} autoComplete="off" className={`${field} ${className}`} {...props} />;
}

export function Select({ className = "", ...props }: SelectHTMLAttributes<HTMLSelectElement>) {
  return <select className={`${field} cursor-pointer pr-8 ${className}`} {...props} />;
}

export function Switch({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative h-6 w-10 shrink-0 rounded-full border transition disabled:opacity-45 ${checked ? "border-accent bg-accent" : "border-line bg-raised"}`}
    >
      <span className={`absolute left-0.5 top-0.5 size-[18px] rounded-full transition-transform duration-200 ${checked ? "translate-x-4 bg-accent-ink" : "bg-muted"}`} />
    </button>
  );
}

/** Réglage : intitulé à gauche, contrôle à droite. */
export function Row({ title, hint, children }: { title: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-8 gap-y-3 border-b border-line py-4 last:border-0">
      <div className="min-w-56 flex-1">
        <div className="font-medium">{title}</div>
        {hint && <div className="mt-0.5 max-w-prose text-[13px] text-muted">{hint}</div>}
      </div>
      <div className="flex w-full max-w-72 items-center justify-end gap-2">{children}</div>
    </div>
  );
}

export function when(iso: string) {
  return new Date(iso).toLocaleString(locale(), { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
}

export function duration(ms: number) {
  if (ms < 1000) return `${ms} ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(1).replace(".", tr(",", "."))} s`;
  return `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`;
}

export const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
