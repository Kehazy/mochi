// Démonstration de l'accord, regard des mascottes et numéro de la dernière version.
const $ = (name) => document.querySelector(`[data-${name}]`);
const demo = $("demo");
const text = JSON.parse(demo.dataset.demo);
let step = 0;

const agent = (id) => document.querySelector(`[data-agent="${id}"]`);
function react(id, move) {
  const el = agent(id);
  el.classList.remove("hop", "no");
  void el.offsetWidth; // Relance l'animation.
  el.classList.add(move);
}
function show() {
  const s = text.steps[step];
  document.querySelectorAll(".agent").forEach((a) => a.classList.toggle("asking", a.dataset.agent === s?.agent));
  demo.classList.toggle("finished", !s);
  $("name").textContent = s ? s.name : "Manager";
  $("asks").textContent = s ? text.asks : "";
  $("title").textContent = s ? s.title : text.end;
  $("note").textContent = s ? s.note : "";
  $("deny").hidden = !s;
  $("allow").textContent = s ? text.allow : text.again;
  if (s) {
    $("code").textContent = s.code;
    $("code").classList.toggle("diff", s.code.startsWith("+"));
  } else {
    for (const a of document.querySelectorAll(".agent")) react(a.dataset.agent, "hop");
  }
}
function answer(ok) {
  const s = text.steps[step];
  if (!s) {
    step = 0;
    return show();
  }
  react(s.agent, ok ? "hop" : "no");
  step++;
  show();
  // Le résultat de la réponse précédente reste lisible au-dessus de la demande suivante.
  const last = $("note");
  const line = document.createElement("b");
  line.className = ok ? "yes" : "nope";
  line.textContent = `${ok ? s.done : text.denied} `;
  last.prepend(line);
}
$("allow").addEventListener("click", () => answer(true));
$("deny").addEventListener("click", () => answer(false));
show();

// Les yeux suivent le pointeur, comme dans l'application.
if (matchMedia("(hover: hover) and (prefers-reduced-motion: no-preference)").matches) {
  const looks = [...document.querySelectorAll(".lineup .mochi-look")];
  let frame = 0;
  addEventListener("pointermove", (e) => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      for (const look of looks) {
        const r = look.ownerSVGElement.getBoundingClientRect();
        const [x, y] = [e.clientX - r.x - r.width / 2, e.clientY - r.y - r.height / 2];
        const far = Math.max(Math.hypot(x, y), 1);
        const pull = Math.min(far / 60, 5);
        look.style.transform = `translate(${(x / far) * pull}px, ${(y / far) * pull * 0.8}px)`;
      }
    });
  }, { passive: true });
}

fetch("/api/telecharger?version")
  .then((r) => r.json())
  .then(({ version }) => version && document.querySelectorAll("[data-version]").forEach((e) => (e.textContent = version)))
  .catch(() => {});
