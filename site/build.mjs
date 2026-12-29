// Construit le site dans public/ : la page française et la page anglaise.
// Les images viennent de docs/images, ou de GitHub quand seul ce dossier est envoyé à Vercel.
import fs from "node:fs/promises";
import path from "node:path";
import { createRequire } from "node:module";

const repo = "https://github.com/Kehazy/mochi";
const out = "public";
const host = process.env.VERCEL_PROJECT_PRODUCTION_URL;
const base = host ? `https://${host}` : "";

async function image(name) {
  try {
    return await fs.readFile(path.join("../docs/images", name));
  } catch {
    const res = await fetch(`https://raw.githubusercontent.com/Kehazy/mochi/main/docs/images/${name}`);
    if (!res.ok) throw new Error(`${name} : ${res.status}`);
    return Buffer.from(await res.arrayBuffer());
  }
}

const agents = [
  ["glasses", "Research", "Cherche et analyse les informations", "Finds and analyses information"],
  ["tie", "Analyst", "Analyse les résultats, propose des améliorations", "Analyses results, suggests improvements"],
  ["headset", "Developer", "Écrit le code", "Writes the code"],
  ["crown", "Manager", "Répartit le travail et conclut la mission", "Distributes the work and concludes the mission"],
  ["beret", "Designer", "Dessine les interfaces", "Designs the interfaces"],
  ["magnifier", "Tester", "Teste et trouve les bugs", "Tests and finds bugs"],
  ["shield", "Security", "Vérifie les risques de sécurité", "Reviews the security risks"],
];
const svg = Object.fromEntries(
  await Promise.all(agents.map(async ([id]) => [id, (await image(`agents/${id}.svg`)).toString("utf8").replace(/ width="116" height="116"/, "").replace(/class="mochi[^"]*"/, 'class="mochi"')])),
);

function page(lang) {
  const t = (fr, en) => (lang === "fr" ? fr : en);
  const download = (label) => `<a class="button primary" href="/api/telecharger">${label}</a>`;
  const demo = {
    allow: t("Autoriser", "Allow"),
    deny: t("Refuser", "Refuse"),
    asks: t("demande votre accord", "asks for your approval"),
    denied: t("Refusé. Rien n'a changé sur le PC.", "Refused. Nothing changed on the PC."),
    end: t("C'est fini. Vous avez tout décidé.", "All done. You made every decision."),
    again: t("Recommencer", "Start again"),
    steps: [
      { agent: "headset", name: "Developer", title: t("Écrire index.html", "Write index.html"), note: t("Un nouveau fichier sera créé.", "A new file will be created."), code: `+<!doctype html>\n+<html lang="${lang}">\n+  <h1>${t("Horloge", "Clock")}</h1>\n+  <script src="${t("horloge", "clock")}.js"></script>\n+</html>`, done: t("index.html est créé.", "index.html is created.") },
      { agent: "magnifier", name: "Tester", title: t("Lancer une commande", "Run a command"), note: t("Elle garde vos droits Windows. Relisez-la.", "It keeps your Windows permissions. Read it first."), code: "npm test", done: t("Les tests sont lancés.", "The tests are running.") },
      { agent: "headset", name: "Developer", title: t("Supprimer ancien.html", "Delete old.html"), note: t("Demandé à chaque fois, même en mode automatique.", "Asked every time, even in automatic mode."), code: t("ancien.html, vers la corbeille", "old.html, to the recycle bin"), done: t("Le fichier est à la corbeille.", "The file is in the recycle bin.") },
    ],
  };
  const asks = [
    [t("Range ce dossier par type de fichier.", "Sort this folder by file type."), t("MOCHI lit, crée et déplace des fichiers dans le dossier que vous choisissez.", "MOCHI reads, creates and moves files in the folder you choose.")],
    [t("Trouve l'erreur sur cette capture.", "Find the error in this screenshot."), t("Collez ou glissez une image dans la conversation, si votre modèle sait les lire.", "Paste or drop an image in the conversation, if your model can read them.")],
    [t("Ouvre YouTube.", "Open YouTube."), t("Il ouvre un site, ou une application du menu Démarrer.", "It opens a website, or an application from the Start menu.")],
    [t("Tape ce message dans la fenêtre ouverte.", "Type this message in the open window."), t("Le contrôle de l'écran est désactivé au départ. Une fois activé, chaque texte vous est montré en entier avant d'être tapé.", "Screen control is off at first. Once turned on, each text is shown to you in full before it is typed.")],
    [t("Ajoute une tâche dans mon outil de suivi.", "Add a task to my tracker."), t("Branchez un serveur MCP pour lui donner de nouveaux outils.", "Connect an MCP server to give it new tools.")],
    [t("Crée une page web avec toute l'équipe.", "Build a web page with the whole team."), t("La mission est découpée entre les agents. Si vous l'arrêtez, elle reprend plus tard sans refaire ce qui est terminé.", "The mission is split between the agents. If you stop it, it resumes later without redoing completed work.")],
  ];
  const levels = [
    [t("Lire, chercher, planifier", "Read, search, plan"), t("Sans demander", "Without asking"), "ok"],
    [t("Écrire un fichier, lancer une commande, ouvrir un site", "Write a file, run a command, open a website"), t("Vous demande, sauf en mode automatique", "Asks you, except in automatic mode"), "warn"],
    [t("Supprimer, lire un fichier de secrets, taper un texte à l'écran", "Delete, read a secrets file, type text on screen"), t("Vous demande à chaque fois", "Asks you every time"), "danger"],
  ];
  const steps = [
    [t("Télécharger et lancer", "Download and run"), t("Pour Windows 11, 64 bits, sans droits administrateur. Windows peut afficher un avertissement SmartScreen, car l'installateur n'a pas de certificat payant. Si vous faites confiance à MOCHI, cliquez sur « Informations complémentaires », puis « Exécuter quand même ».", "For 64-bit Windows 11, no administrator rights needed. Windows may show a SmartScreen warning, because the installer has no paid certificate. If you trust MOCHI, click “More info”, then “Run anyway”.")],
    [t("Coller une clé", "Paste a key"), t("Anthropic, OpenAI, xAI, OpenRouter ou Groq : MOCHI la reconnaît et choisit un modèle. Sans clé, il fonctionne sur votre PC avec Ollama, ou avec Mochi Brain et un modèle que vous ajoutez.", "Anthropic, OpenAI, xAI, OpenRouter or Groq: MOCHI recognizes it and chooses a model. Without a key, it works on your PC with Ollama, or with Mochi Brain and a model you add.")],
    [t("Choisir un dossier et demander", "Choose a folder and ask"), t("Décrivez le résultat voulu avec vos mots. Pour un gros travail, ouvrez la page Équipe.", "Describe the result you want in your own words. For a big job, open the Team page.")],
  ];
  const questions = [
    [t("Est-ce gratuit ?", "Is it free?"), t("MOCHI se télécharge gratuitement. L'IA, elle, est facturée par le fournisseur de votre clé, selon votre usage. Une mission d'équipe consomme nettement plus qu'une conversation : vous pouvez en limiter les jetons et la durée. Avec un modèle sur votre PC, rien n'est facturé.", "MOCHI is free to download. The AI itself is billed by your key's provider, according to your usage. A team mission uses noticeably more than a conversation: you can cap its tokens and duration. With a model on your PC, nothing is billed.")],
    [t("Où vont mes données ?", "Where does my data go?"), t("Ce que l'agent lit et les images jointes partent chez le fournisseur que vous avez choisi. Avec un modèle sur votre PC, ces données n'en sortent pas. Vos clés sont rangées dans le Gestionnaire d'identification Windows. L'historique, lui, est enregistré en clair sur votre PC.", "What the agent reads and the images you attach go to the provider you chose. With a model on your PC, that data does not leave it. Your keys are kept in Windows Credential Manager. The history is stored unencrypted on your PC.")],
    [t("Quels sont les risques ?", "What are the risks?"), t("Une commande que vous autorisez garde vos droits Windows : elle peut toucher des fichiers hors du dossier choisi. Il n'y a pas de bac à sable. Relisez avant d'accepter, et gardez le mode automatique pour les dossiers sans importance.", "A command you allow keeps your Windows permissions: it can touch files outside the chosen folder. There is no sandbox. Read before accepting, and keep automatic mode for folders that don't matter.")],
    [t("Comment tout arrêter ?", "How do I stop everything?"), t("Le bouton rouge arrête la tâche et ses commandes. Pendant le contrôle de l'écran, Ctrl+Alt+S arrête tout, même si MOCHI n'est pas au premier plan.", "The red button stops the task and its commands. During screen control, Ctrl+Alt+S stops everything, even when MOCHI is in the background.")],
    [t("Et les mises à jour ?", "What about updates?"), t("MOCHI signale les nouvelles versions et les installe quand vous cliquez. La version 0.2.1 et les précédentes doivent être remplacées à la main une dernière fois.", "MOCHI reports new versions and installs them when you click. Version 0.2.1 and earlier must be replaced by hand one last time.")],
  ];
  const [shot, alt] = lang === "fr" ? ["workflow.png", "Une mission terminée : les tâches de chaque agent et leurs dépendances."] : ["team.en.png", "The Team page and its agents."];
  const title = t("MOCHI, une équipe d'agents IA sur votre PC", "MOCHI, a team of AI agents on your PC");
  const about = t("MOCHI lit, écrit, lance des commandes et ouvre vos applications sous Windows. Il demande avant toute action sensible.", "MOCHI reads, writes, runs commands and opens your applications on Windows. It asks before any sensitive action.");
  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<meta name="description" content="${about}">
<meta name="theme-color" content="#f4b0b2">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${about}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="MOCHI">
<meta property="og:url" content="${base}${t("/", "/en")}">
<meta property="og:locale" content="${t("fr_FR", "en_US")}">
<meta property="og:image" content="${base}/images/${t("apercu", "preview")}.png">
<meta property="og:image:type" content="image/png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="${t("Les sept mascottes de MOCHI, alignées.", "The seven MOCHI mascots in a row.")}">
<meta name="twitter:card" content="summary_large_image">
<link rel="canonical" href="${base}${t("/", "/en")}">
<link rel="alternate" hreflang="fr" href="${base}/">
<link rel="alternate" hreflang="en" href="${base}/en">
<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="preload" href="/fonts/sans.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/style.css">
<script src="/main.js" defer></script>
</head>
<body>
<a class="skip" href="#contenu">${t("Aller au contenu", "Skip to content")}</a>
<header class="wrap bar">
  <a class="logo" href="${t("/", "/en")}"><img src="/icon.svg" alt="" width="34" height="34">MOCHI</a>
  <nav aria-label="${t("Sections", "Sections")}">
    <a href="#demander">${t("Que demander", "What to ask")}</a>
    <a href="#equipe">${t("L'équipe", "The team")}</a>
    <a href="#accord">${t("Votre accord", "Your approval")}</a>
    <a href="#installer">${t("Installer", "Install")}</a>
  </nav>
  <a class="lang" href="${t("/en", "/")}" hreflang="${t("en", "fr")}" lang="${t("en", "fr")}">${t("English", "Français")}</a>
</header>
<main id="contenu">
<section class="hero">
  <div class="wrap split">
    <div>
      <h1>${t("<span>Une équipe d'IA sur votre PC.</span> <span>Elle demande avant d'agir.</span>", "<span>A team of AI agents on your PC.</span> <span>It asks before it acts.</span>")}</h1>
      <p class="lead">${t("Décrivez un résultat. MOCHI lit, écrit, lance des commandes et ouvre vos applications. Avant chaque action sensible, il vous montre exactement ce qu'il va faire.", "Describe a result. MOCHI reads, writes, runs commands and opens your applications. Before each sensitive action, it shows you exactly what it is about to do.")}</p>
      <div class="actions">${download(t("Télécharger pour Windows", "Download for Windows"))}<a class="button" href="${repo}">${t("Voir le code", "View the code")}</a></div>
      <p class="small">Version <span data-version>0.4.0</span>, Windows 11, ${t("21 Mo", "21 MB")}</p>
    </div>
    <div class="demo" data-demo='${JSON.stringify(demo).replaceAll("&", "&amp;").replaceAll("'", "&#39;").replaceAll("<", "&lt;")}'>
      <div class="ask" aria-live="polite">
        <p class="who"><b data-name>Developer</b> <span data-asks>${demo.asks}</span></p>
        <p class="what" data-title>${demo.steps[0].title}</p>
        <p class="note" data-note>${demo.steps[0].note}</p>
        <pre data-code>${demo.steps[0].code.replaceAll("<", "&lt;")}</pre>
        <div class="answer"><button class="button deny" type="button" data-deny>${demo.deny}</button><button class="button primary" type="button" data-allow>${demo.allow}</button></div>
      </div>
      <p class="small">${t("Démonstration : essayez, rien ne se passe sur votre PC.", "Demo: try it, nothing happens on your PC.")}</p>
    </div>
  </div>
  <div class="floor"><div class="wrap lineup" aria-hidden="true">${agents.map(([id]) => `<div class="agent ${id}" data-agent="${id}">${svg[id]}</div>`).join("")}</div></div>
</section>

<section class="wrap block" id="demander">
  <h2>${t("Demandez avec vos mots", "Ask in your own words")}</h2>
  <dl class="asks">${asks.map(([q, a]) => `<div><dt>${q}</dt><dd>${a}</dd></div>`).join("")}</dl>
</section>

<section class="wrap block" id="equipe">
  <div class="intro">
    <h2>${t("Sept agents, chacun son métier", "Seven agents, each with a job")}</h2>
    <p>${t("Ils se parlent directement et travaillent en même temps quand leurs tâches sont indépendantes. Vous pouvez aussi créer les vôtres, avec leur modèle, leurs outils et leurs permissions.", "They talk to each other directly and work at the same time when their tasks are independent. You can also create your own, with their own model, tools and permissions.")}</p>
  </div>
  <div class="team">
    <ul>${["crown", "glasses", "headset", "beret", "magnifier", "tie", "shield"].map((id) => agents.find((a) => a[0] === id)).map(([id, name, fr, en]) => `<li><span class="face">${svg[id]}</span><span><b>${name}</b>${t(fr, en)}</span></li>`).join("")}</ul>
    <figure><img src="/images/${shot}" alt="${alt}" width="1320" height="840" loading="lazy"><figcaption class="small">${t("Capture prise pendant un test automatique, avec des réponses d'IA préparées à l'avance.", "Screenshot taken during an automated test, with AI responses prepared in advance.")}</figcaption></figure>
  </div>
</section>

<section class="wrap block" id="accord">
  <div class="intro">
    <h2>${t("Vous décidez de ce qui compte", "You decide what matters")}</h2>
    <p>${t("MOCHI affiche le texte, la commande ou la modification en entier. Vous acceptez, ou vous refusez en expliquant pourquoi. Le journal garde la trace de chaque action.", "MOCHI shows the text, the command or the change in full. You accept, or refuse and explain why. The log keeps track of every action.")}</p>
  </div>
  <ul class="levels">${levels.map(([a, b, c]) => `<li class="${c}"><span>${a}</span><b>${b}</b></li>`).join("")}</ul>
  <p class="aside">${t("MOCHI refuse de taper dans un champ de mot de passe ou de taper un numéro de carte.", "MOCHI refuses to type in a password field or to type a card number.")} <a href="${repo}/blob/main/docs/SECURITE.md">${t("Lire la sécurité et les limites", "Read about security and limits (in French)")}</a></p>
</section>

<section class="install" id="installer">
  <div class="wrap block">
    <h2>${t("Prêt en trois étapes", "Ready in three steps")}</h2>
    <ol>${steps.map(([a, b]) => `<li><h3>${a}</h3><p>${b}</p></li>`).join("")}</ol>
    <div class="actions">${download(`${t("Télécharger MOCHI", "Download MOCHI")} <span data-version>0.4.0</span>`)}<a class="button" href="${repo}/releases/latest">${t("Nouveautés et empreinte du fichier", "What's new and file checksum")}</a></div>
  </div>
</section>

<section class="wrap block faq" id="questions">
  <h2>${t("Avant de l'installer", "Before you install it")}</h2>
  <div>${questions.map(([q, a]) => `<details><summary>${q}</summary><p>${a}</p></details>`).join("")}</div>
</section>
</main>
<footer class="wrap"><span>MOCHI</span><a href="${repo}">GitHub</a><a href="${repo}/issues">${t("Signaler un problème", "Report a problem")}</a><span class="small">${t("Ce site n'utilise aucun cookie.", "This site uses no cookies.")}</span></footer>
</body>
</html>
`;
}

await fs.rm(out, { recursive: true, force: true });
for (const dir of ["en", "fonts", "images"]) await fs.mkdir(path.join(out, dir), { recursive: true });
// En français, la ponctuation double ne se sépare pas du mot voisin.
const french = page("fr").replaceAll("« ", "«\u00a0").replace(/ ([»?:])(?=[\s<,.])/g, "\u00a0$1");
await fs.writeFile(`${out}/index.html`, french);
await fs.writeFile(`${out}/en/index.html`, page("en"));
for (const file of ["style.css", "main.js", "icon.svg"]) await fs.copyFile(file, `${out}/${file}`);
for (const name of ["workflow.png", "team.en.png", "apercu.png", "preview.png"]) await fs.writeFile(`${out}/images/${name}`, await image(name));
const require = createRequire(import.meta.url);
for (const [to, font] of [["sans", "hanken-grotesk"], ["mono", "jetbrains-mono"]]) {
  const css = require.resolve(`@fontsource-variable/${font}/index.css`);
  await fs.copyFile(path.join(path.dirname(css), `files/${font}-latin-wght-normal.woff2`), `${out}/fonts/${to}.woff2`);
}
console.log("Site construit dans public/");
