import { Download, LoaderCircle } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp } from "../hooks/useApp";
import { api } from "../services/api";
import { tr } from "../services/i18n";
import { notesIn } from "../services/update";
import { Markdown } from "./Markdown";
import { Button, Row, Switch } from "./ui";

/** Réglage, recherche et installation des mises à jour. */
export function Updates() {
  const { boot, update, saveSettings, checkUpdate, fail } = useApp();
  const [state, setState] = useState<"idle" | "checking" | "latest" | "installing">("idle");
  const [percent, setPercent] = useState(0);
  useEffect(() => {
    const listening = api.onUpdateProgress(({ received, total }) => setPercent(total ? Math.round((received / total) * 100) : 0));
    return () => void listening.then((stop) => stop());
  }, []);
  if (!boot!.updates) return null;

  const check = async () => {
    setState("checking");
    try {
      setState((await checkUpdate()) ? "idle" : "latest");
    } catch (e) {
      setState("idle");
      fail(e);
    }
  };
  const install = async () => {
    setPercent(0);
    setState("installing");
    // En cas de succès, MOCHI se ferme : seul un échec revient ici.
    await api.installUpdate().catch(fail);
    setState("idle");
  };
  return (
    <>
      {update && (
        <section className="mb-4 rounded-2xl border border-accent/60 bg-panel p-5">
          <h3 className="text-base font-semibold">{tr(`Version ${update.version} disponible`, `Version ${update.version} available`)}</h3>
          <div className="mt-2 max-h-72 overflow-y-auto text-[13.5px]"><Markdown text={notesIn(boot!.language, update.notes)} /></div>
          <div className="mt-4 flex flex-wrap items-center gap-3">
            <Button tone="primary" disabled={state === "installing"} onClick={() => void install()}>
              {state === "installing" ? <LoaderCircle size={16} className="animate-spin" /> : <Download size={16} />} {state === "installing" ? tr(`Téléchargement ${percent} %`, `Downloading ${percent}%`) : tr("Installer et redémarrer", "Install and restart")}
            </Button>
            <span className="text-[13px] text-muted">{tr("MOCHI se ferme quelques secondes. Vos conversations et réglages sont gardés.", "MOCHI closes for a few seconds. Your conversations and settings are kept.")}</span>
          </div>
        </section>
      )}
      <Row title={tr("Mises à jour", "Updates")} hint={state === "latest" ? tr("MOCHI est à jour.", "MOCHI is up to date.") : tr("Au lancement, demande à GitHub s'il existe une nouvelle version. Rien ne s'installe sans votre clic.", "At startup, asks GitHub whether there is a new version. Nothing is installed without your click.")}>
        <Button aria-label={tr("Rechercher une mise à jour", "Check now for updates")} disabled={state !== "idle" && state !== "latest"} onClick={() => void check()}>
          {state === "checking" && <LoaderCircle size={15} className="animate-spin" />} {tr("Rechercher", "Check now")}
        </Button>
        <Switch checked={boot!.settings.check_updates} label={tr("Rechercher au lancement", "Check at startup")} onChange={(check_updates) => void saveSettings({ check_updates })} />
      </Row>
    </>
  );
}
