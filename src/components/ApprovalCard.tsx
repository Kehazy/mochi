import { ShieldAlert, ShieldQuestion } from "lucide-react";
import { motion } from "motion/react";
import { useState } from "react";
import { useApp } from "../hooks/useApp";
import type { Approval, Decision } from "../services/types";
import { PreviewView } from "./Preview";
import { Button, Input } from "./ui";
import { tr } from "../services/i18n";

export function ApprovalCard({ approval, from }: { approval: Approval; from?: React.ReactNode }) {
  const decide = useApp((s) => s.decide);
  const [feedback, setFeedback] = useState("");
  const [sent, setSent] = useState(false);
  const critical = approval.risk === "critical";
  const answer = (d: Decision) => {
    setSent(true);
    void decide(approval.id, d).finally(() => setSent(false));
  };
  const Icon = critical ? ShieldAlert : ShieldQuestion;
  return (
    <motion.section
      role="alertdialog"
      aria-label={tr(`Confirmation : ${approval.label}`, `Confirmation: ${approval.label}`)}
      initial={{ opacity: 0, y: 16 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 8 }}
      transition={{ duration: 0.22, ease: [0.2, 0.8, 0.2, 1] }}
      className={`rounded-2xl border bg-raised p-4 shadow-xl ${critical ? "border-danger/60" : "border-warn/50"}`}
    >
      {from}
      <div className="flex gap-3">
        <Icon size={20} className={`mt-0.5 shrink-0 ${critical ? "text-danger" : "text-warn"}`} />
        <div className="min-w-0 flex-1">
          <h2 className="selectable break-words font-semibold">{approval.label}</h2>
          <p className="text-[13px] text-muted">{approval.reason || tr("Confirmation demandée par vos réglages.", "Confirmation required by your settings.")}</p>
        </div>
      </div>
      <div className="mt-3">
        <PreviewView preview={approval.preview} />
      </div>
      <form
        className="mt-3 flex flex-wrap items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (feedback.trim()) answer({ decision: "deny", feedback });
        }}
      >
        <Input
          value={feedback}
          onChange={(e) => setFeedback(e.target.value)}
          placeholder={tr("Refuser en expliquant pourquoi…", "Refuse and explain why…")}
          aria-label={tr("Commentaire de refus", "Reason for refusing")}
          className="min-w-48 flex-1"
        />
        <Button tone="danger" disabled={sent} onClick={() => answer({ decision: "deny", feedback })}>
          {tr("Refuser", "Refuse")}
        </Button>
        {approval.grantable && (
          <Button disabled={sent} title={tr("Vaut pour les actions semblables, jusqu'à la fin de cette tâche", "Applies to similar actions, until the end of this task")} onClick={() => answer({ decision: "allow_for_task" })}>
            {tr("Autoriser pour la tâche", "Allow for this task")}
          </Button>
        )}
        <Button tone="primary" disabled={sent} onClick={() => answer({ decision: "allow" })}>
          {tr("Autoriser", "Allow")}
        </Button>
      </form>
    </motion.section>
  );
}
