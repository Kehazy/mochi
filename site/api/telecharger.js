// Mène toujours à l'installateur de la dernière version publiée, sans republier le site.
const releases = "https://github.com/Kehazy/mochi/releases/latest";

export async function GET(request) {
  let version = null;
  let url = releases;
  try {
    const res = await fetch(`${releases}/download/latest.json`, { signal: AbortSignal.timeout(5000) });
    const latest = await res.json();
    const found = latest.platforms["windows-x86_64"].url;
    if (found.startsWith("https://github.com/Kehazy/mochi/releases/download/")) [version, url] = [latest.version, found];
  } catch {
    // GitHub ne répond pas : la page des versions reste une bonne destination.
  }
  const headers = { "cache-control": version ? "public, s-maxage=600" : "no-store" };
  if (new URL(request.url).searchParams.has("version")) return Response.json({ version }, { headers });
  return new Response(null, { status: 302, headers: { ...headers, location: url } });
}
