import { X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect } from "react";
import { Mochi } from "./components/Mochi";
import { Sidebar } from "./components/Sidebar";
import { IconButton } from "./components/ui";
import { useApp } from "./hooks/useApp";
import { useTeam } from "./hooks/useTeam";
import { BrainPage } from "./pages/BrainPage";
import { ChatPage } from "./pages/ChatPage";
import { JournalPage } from "./pages/JournalPage";
import { LearningPage } from "./pages/LearningPage";
import { SettingsPage } from "./pages/SettingsPage";
import { TeamPage } from "./pages/TeamPage";
import { api } from "./services/api";
import { tr } from "./services/i18n";

export function App() {
  const { boot, fatal, view, error, init, clearError, startNew } = useApp();

  const initTeam = useTeam((s) => s.init);
  useEffect(() => {
    void init();
    void initTeam();
  }, [init, initTeam]);

  useEffect(() => {
    const listening = api.onOpen(({ mission, id }) => {
      if (mission) useApp.getState().show("team");
      void (mission ? useTeam : useApp).getState().open(id);
    });
    return () => void listening.then((stop) => stop());
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        startNew();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [startNew]);

  if (fatal || !boot) {
    return (
      <main className="grid h-full place-items-center p-8 text-center">
        <div className="max-w-md">
          <Mochi mood={fatal ? "failed" : "idle"} size={72} className="mx-auto" />
          {fatal && (
            <>
              <h1 className="mt-5 text-lg font-semibold">{tr("MOCHI n'a pas pu démarrer", "MOCHI could not start")}</h1>
              <p className="selectable mt-2 text-muted">{fatal}</p>
            </>
          )}
        </div>
      </main>
    );
  }

  return (
    <div className="flex h-full">
      <Sidebar />
      <main className="relative min-w-0 flex-1">
        {view === "chat" && <ChatPage />}
        {view === "team" && <TeamPage />}
        {view === "brain" && <BrainPage />}
        {view === "learning" && <LearningPage />}
        {view === "settings" && <SettingsPage />}
        {view === "journal" && <JournalPage />}
        <AnimatePresence>
          {error && (
            <motion.div
              role="alert"
              initial={{ opacity: 0, y: -12 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -12 }}
              className="absolute inset-x-0 top-3 z-50 mx-auto flex w-fit max-w-[min(36rem,calc(100%-2rem))] items-start gap-3 rounded-xl border border-danger/40 bg-raised py-2.5 pl-4 pr-2 shadow-xl"
            >
              <span className="selectable py-0.5">{error}</span>
              <IconButton label={tr("Fermer le message", "Dismiss message")} onClick={clearError}>
                <X size={16} />
              </IconButton>
            </motion.div>
          )}
        </AnimatePresence>
      </main>
    </div>
  );
}
