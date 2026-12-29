import { create } from "zustand";
import { api } from "../services/api";
import { reduce, toSession, type Session } from "../services/session";
import type { AgentEvent, Bootstrap, Conversation, Decision, Envelope, Picture, Settings, UpdateInfo } from "../services/types";

export type View = "chat" | "team" | "brain" | "learning" | "settings" | "journal";
export type SettingsTab = "models" | "plugins" | "connectors" | "mcp" | "memory" | "general";

interface AppState {
  boot: Bootstrap | null;
  fatal: string;
  view: View;
  tab: SettingsTab;
  conversations: Conversation[];
  query: string;
  currentId: string | null;
  session: Session | null;
  /** Dossier choisi avant le premier message d'une nouvelle conversation. */
  draftWorkspace: string | null;
  running: Record<string, boolean>;
  waiting: Record<string, boolean>;
  error: string;
  /** Propositions à valider, et nombre de bilans reçus depuis l'ouverture. */
  proposals: number;
  learned: number;
  /** Version plus récente, si GitHub en annonce une. */
  update: UpdateInfo | null;

  init: () => Promise<void>;
  show: (view: View, tab?: SettingsTab) => void;
  fail: (e: unknown) => void;
  clearError: () => void;
  refresh: (query?: string) => Promise<void>;
  open: (id: string) => Promise<void>;
  startNew: () => void;
  send: (text: string, images?: Picture[]) => Promise<boolean>;
  stop: () => Promise<void>;
  decide: (id: string, d: Decision) => Promise<void>;
  chooseFolder: () => Promise<void>;
  clearFolder: () => Promise<void>;
  rename: (id: string, title: string) => Promise<void>;
  remove: (id: string) => Promise<void>;
  saveSettings: (patch: Partial<Settings>) => Promise<boolean>;
  setSecret: (name: string, value: string) => Promise<boolean>;
  addKey: (value: string) => Promise<boolean>;
  checkUpdate: () => Promise<UpdateInfo | null>;
  refreshLearning: () => Promise<void>;
}

/** Évènements reçus pendant le chargement d'une conversation, rejoués ensuite. */
let queue: AgentEvent[] | null = null;
let listening = false;
let saves = 0;
let saving: Promise<unknown> = Promise.resolve();

export const useApp = create<AppState>((set, get) => {
  const receive = ({ conversation_id, event }: Envelope) => {
    if (event.type === "learned") {
      set((s) => ({ learned: s.learned + 1 }));
      void get().refreshLearning();
      return;
    }
    // Les missions d'équipe sont suivies par useTeam.
    if (event.type.startsWith("team_") || conversation_id.includes(":")) return;
    apply(conversation_id, event as AgentEvent);
  };
  const apply = (conversation_id: string, event: AgentEvent) => {
    if (event.type === "run_started") set((s) => ({ running: { ...s.running, [conversation_id]: true } }));
    if (event.type === "approval_requested") set((s) => ({ waiting: { ...s.waiting, [conversation_id]: true } }));
    if (event.type === "approval_resolved") set((s) => ({ waiting: { ...s.waiting, [conversation_id]: false } }));
    if (event.type === "run_finished") {
      set((s) => ({ running: { ...s.running, [conversation_id]: false }, waiting: { ...s.waiting, [conversation_id]: false } }));
      void get().refresh();
    }
    if (conversation_id !== get().currentId) return;
    if (queue) {
      queue.push(event);
      return;
    }
    set((s) => (s.session ? { session: reduce(s.session, event) } : {}));
    if (event.type === "action" && event.action.tool === "project_tasks" && event.action.status === "ok") {
      api.open(conversation_id).then(
        (d) => set((s) => (s.session && s.currentId === conversation_id ? { session: { ...s.session, tasks: d.tasks } } : {})),
        get().fail,
      );
    }
  };

  const applyBoot = (boot: Bootstrap) => {
    if (get().boot && boot.language !== document.documentElement.lang) {
      // Les textes sont fixés au chargement : on recharge la page, là où l'utilisateur se trouvait.
      sessionStorage.setItem("reopen", get().tab);
      location.reload();
      return;
    }
    document.documentElement.dataset.theme = boot.settings.theme;
    set({ boot });
  };

  const attempt = async (f: () => Promise<unknown>) => {
    try {
      await f();
      return true;
    } catch (e) {
      get().fail(e);
      return false;
    }
  };

  return {
    boot: null,
    fatal: "",
    view: "chat",
    tab: "models",
    conversations: [],
    query: "",
    currentId: null,
    session: null,
    draftWorkspace: null,
    running: {},
    waiting: {},
    error: "",
    proposals: 0,
    learned: 0,
    update: null,

    init: async () => {
      if (listening) return;
      listening = true;
      try {
        await api.onEvent(receive);
        applyBoot(await api.bootstrap());
        const tab = sessionStorage.getItem("reopen") as SettingsTab | null;
        sessionStorage.removeItem("reopen");
        if (tab) set({ view: "settings", tab });
        await get().refresh();
        await get().refreshLearning();
        // Hors ligne, ou GitHub indisponible : rien à signaler, l'utilisateur n'a rien demandé.
        if (get().boot?.updates && get().boot?.settings.check_updates) void get().checkUpdate().catch(() => {});
      } catch (e) {
        set({ fatal: String(e) });
      }
    },
    show: (view, tab) => set((s) => ({ view, tab: tab ?? s.tab })),
    fail: (e) => set({ error: String(e) }),
    clearError: () => set({ error: "" }),

    refresh: async (query) => {
      const q = query ?? get().query;
      set({ query: q });
      await attempt(async () => {
        const conversations = await api.conversations(q);
        if (get().query !== q) return;
        set((s) => {
          const same = conversations.find((c) => c.id === s.session?.conversation.id);
          return s.session && same
            ? { conversations, session: { ...s.session, conversation: { ...s.session.conversation, title: same.title } } }
            : { conversations };
        });
      });
    },

    open: async (id) => {
      set({ view: "chat", currentId: id, session: null });
      queue = [];
      const ok = await attempt(async () => {
        const detail = await api.open(id);
        if (get().currentId !== id) return;
        const pending = queue ?? [];
        queue = null;
        set((s) => ({ session: pending.reduce(reduce, toSession(detail)), running: { ...s.running, [id]: detail.running } }));
      });
      if (!ok && get().currentId === id) {
        queue = null;
        set({ currentId: null });
      }
    },

    startNew: () => {
      queue = null;
      set({ view: "chat", currentId: null, session: null });
    },

    send: async (text, images = []) =>
      attempt(async () => {
        let id = get().currentId;
        if (!id) {
          id = (await api.create(get().draftWorkspace)).id;
          await get().open(id);
        }
        await api.send(id, text, images);
        await get().refresh();
      }),

    stop: async () => {
      const id = get().currentId;
      if (id) await attempt(() => api.stop(id));
    },
    decide: async (id, d) => {
      await attempt(() => api.resolve(id, d));
    },

    chooseFolder: async () => {
      await attempt(async () => {
        const path = await api.pickFolder();
        if (!path) return;
        const id = get().currentId;
        if (id) {
          await api.setWorkspace(id, path);
          await get().open(id);
        } else set({ draftWorkspace: path });
      });
    },
    clearFolder: async () => {
      const id = get().currentId;
      if (!id) return set({ draftWorkspace: null });
      await attempt(async () => {
        await api.setWorkspace(id, null);
        await get().open(id);
      });
    },

    rename: async (id, title) => {
      await attempt(() => api.rename(id, title));
      set((s) =>
        s.session?.conversation.id === id
          ? { session: { ...s.session, conversation: { ...s.session.conversation, title } } }
          : {},
      );
      await get().refresh();
    },
    remove: async (id) => {
      if (await attempt(() => api.remove(id))) {
        if (get().currentId === id) get().startNew();
        await get().refresh();
      }
    },

    saveSettings: async (patch) => {
      const boot = get().boot;
      if (!boot) return false;
      // Affiché tout de suite, puis enregistré dans l'ordre : deux réglages rapprochés ne s'écrasent pas.
      const settings = { ...boot.settings, ...patch };
      applyBoot({ ...boot, settings });
      const turn = ++saves;
      const result = saving.then(() => api.saveSettings(settings));
      saving = result.catch(() => {});
      return attempt(async () => {
        try {
          const saved = await result;
          if (turn === saves) applyBoot(saved);
        } catch (e) {
          applyBoot(await api.bootstrap());
          throw e;
        }
      });
    },
    setSecret: (name, value) => attempt(async () => applyBoot(await api.setSecret(name, value))),
    refreshLearning: async () => {
      await attempt(async () => set({ proposals: (await api.learning()).proposals.length }));
    },
    checkUpdate: async () => {
      const update = await api.checkUpdate();
      set({ update });
      return update;
    },
    addKey: (value) => {
      get().clearError();
      return attempt(async () => applyBoot(await api.addKey(value)));
    },
  };
});
