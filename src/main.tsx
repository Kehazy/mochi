import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { api } from "./services/api";
import { setLanguage } from "./services/i18n";
import "./styles/index.css";

async function start() {
  // La langue d'abord : les textes de l'application sont lus au chargement de ses modules.
  // Si le moteur ne répond pas, App affiche l'erreur.
  const boot = await api.bootstrap().catch(() => null);
  setLanguage(boot?.language ?? (navigator.language.startsWith("fr") ? "fr" : "en"));
  const { App } = await import("./App");
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}

void start();
