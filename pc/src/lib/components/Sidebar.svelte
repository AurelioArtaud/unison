<script lang="ts">
  import { page } from "$app/state";
  import { House, Search, Library, Heart, ListMusic, Disc3, Mic2, Users, Settings, Download, HardDrive, Sparkles, Trophy } from "@lucide/svelte";
  const main = [
    { href: "/", label: "Accueil", icon: House },
    { href: "/search", label: "Rechercher", icon: Search },
  ];
  const lib = [
    { href: "/library/favorites", label: "Favoris", icon: Heart },
    { href: "/library/playlists", label: "Playlists", icon: ListMusic },
    { href: "/library/albums", label: "Albums", icon: Disc3 },
    { href: "/library/artists", label: "Artistes", icon: Mic2 },
    { href: "/library/downloads", label: "Téléchargements", icon: Download },
    { href: "/library/files", label: "Mes fichiers", icon: HardDrive },
    { href: "/wrapped", label: "Wrapped", icon: Sparkles },
    { href: "/blind", label: "Blind test", icon: Trophy },
  ];
  const is = (h: string) => (h === "/" ? page.url.pathname === "/" : page.url.pathname.startsWith(h));
</script>

<aside class="side glass">
  <a class="brand" href="/">
    <span class="logo"><i></i><i></i><i></i><i></i></span>
    <span class="name">Unison</span>
  </a>

  <nav>
    {#each main as n}
      <a href={n.href} class:active={is(n.href)}><n.icon size={19} />{n.label}</a>
    {/each}
  </nav>

  <div class="group"><Library size={14} />Bibliothèque</div>
  <nav>
    {#each lib as n}
      <a href={n.href} class:active={is(n.href)}><n.icon size={18} />{n.label}</a>
    {/each}
  </nav>

  <div class="spacer"></div>
  <nav>
    <a href="/together" class:active={is("/together")}><Users size={19} />Ensemble</a>
    <a href="/settings" class:active={is("/settings")}><Settings size={19} />Paramètres</a>
  </nav>
</aside>

<style>
  .side { position: fixed; z-index: 20; left: 12px; top: 12px; bottom: 12px; width: calc(var(--sidebar) - 12px); border-radius: 24px; padding: 20px 12px 14px; display: flex; flex-direction: column; gap: 4px; }
  .brand { display: flex; align-items: center; gap: 12px; padding: 4px 12px 20px; }
  .logo { display: flex; align-items: center; gap: 3px; height: 26px; }
  .logo i { width: 4px; border-radius: 3px; background: linear-gradient(180deg, var(--c1), var(--c2)); animation: bar 1.6s ease-in-out infinite; }
  .logo i:nth-child(1) { height: 12px; } .logo i:nth-child(2) { height: 24px; animation-delay: -0.4s; } .logo i:nth-child(3) { height: 17px; animation-delay: -0.8s; } .logo i:nth-child(4) { height: 9px; animation-delay: -1.2s; }
  @keyframes bar { 0%, 100% { transform: scaleY(0.7); } 50% { transform: scaleY(1.15); } }
  .name { font-size: 21px; font-weight: 800; letter-spacing: -0.03em; }
  nav { display: flex; flex-direction: column; gap: 2px; }
  nav a { display: flex; align-items: center; gap: 13px; padding: 10px 14px; border-radius: 14px; font-weight: 650; color: var(--muted); position: relative; transition: background 0.2s, color 0.2s; }
  nav a:hover { color: var(--text); background: var(--surface); }
  nav a.active { color: var(--text); background: var(--surface-2); }
  nav a.active::before { content: ""; position: absolute; left: -12px; top: 50%; width: 4px; height: 20px; transform: translateY(-50%); border-radius: 0 4px 4px 0; background: linear-gradient(180deg, var(--c1), var(--c2)); }
  .group { display: flex; align-items: center; gap: 8px; padding: 20px 14px 8px; font-size: 11px; font-weight: 750; letter-spacing: 0.1em; text-transform: uppercase; color: var(--faint); }
  .spacer { flex: 1; }
</style>
