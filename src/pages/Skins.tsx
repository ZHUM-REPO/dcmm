import { Check, Compass, Shirt } from "lucide-react";
import { useMemo, useState } from "react";
import { Badge, Button, Empty, Modal, Notice, PageHead, Thumb } from "../components/ui";
import { api } from "../lib/api";
import { heroKey, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import type { Hero, InstalledMod } from "../lib/types";
import { activeProfile, isSkin, useApp } from "../store/app";

interface HeroGroup {
  key: string;
  name: string;
  hero: Hero | null;
  skins: InstalledMod[];
  /** Enabled skins, highest priority first. */
  active: InstalledMod[];
}

export function Skins() {
  const library = useApp((s) => s.library);
  const busy = useApp((s) => s.busy.skin);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const browseFor = useApp((s) => s.browseFor);
  const browseHero = useApp((s) => s.browseHero);
  const showInstalled = useApp((s) => s.showInstalled);
  const [open, setOpen] = useState<string | null>(null);

  // Portraits are a nicety; the page works without the Deadlock API.
  const heroes = useAsync(() => api.getHeroes(), [], "hero list");

  const { groups, unassigned } = useMemo(() => {
    const profile = activeProfile(library);
    const order = new Map(profile.entries.map((e, index) => [e.modId, { index, enabled: e.enabled }]));
    const byKey = new Map<string, HeroGroup>();
    const apiHeroes = new Map((heroes.data ?? []).map((h) => [heroKey(h.name), h]));
    const unassigned: InstalledMod[] = [];
    for (const mod of library.mods) {
      if (!isSkin(mod)) continue;
      if (!mod.hero) {
        unassigned.push(mod);
        continue;
      }
      const key = heroKey(mod.hero);
      const group = byKey.get(key) ?? { key, name: apiHeroes.get(key)?.name ?? mod.hero, hero: apiHeroes.get(key) ?? null, skins: [], active: [] };
      group.skins.push(mod);
      byKey.set(key, group);
    }
    for (const group of byKey.values()) {
      group.skins.sort((a, b) => (order.get(a.id)?.index ?? 1e9) - (order.get(b.id)?.index ?? 1e9));
      group.active = group.skins.filter((m) => order.get(m.id)?.enabled);
    }
    const groups = [...byKey.values()].sort((a, b) => a.name.localeCompare(b.name));
    return { groups, unassigned };
  }, [library, heroes.data]);

  const without = (heroes.data ?? []).filter((h) => !groups.some((g) => g.key === heroKey(h.name)));
  const current = groups.find((g) => g.key === open) ?? null;

  const select = async (hero: string, modId: string | null) => {
    const updated = await run("skin", () => api.selectHeroSkin(hero, modId));
    if (updated) setLibrary(updated);
  };

  return (
    <div className="page-inner">
      <PageHead
        title="Hero Skins"
        sub="Choose one look per hero. Picking a skin enables it and switches the hero's other skins off."
        actions={
          <Button variant="primary" icon={<Compass size={15} aria-hidden />} onClick={() => browseFor("")}>
            Find skins
          </Button>
        }
      />

      {unassigned.length > 0 && (
        <Notice tone="info">
          {plural(unassigned.length, "skin")} {unassigned.length === 1 ? "has" : "have"} no hero assigned:{" "}
          {unassigned.slice(0, 4).map((m, i) => (
            <span key={m.id}>
              {i > 0 && ", "}
              <button type="button" className="link" onClick={() => showInstalled(m.id)}>
                {m.name}
              </button>
            </span>
          ))}
          {unassigned.length > 4 && ", …"}. Open one to set its hero.
        </Notice>
      )}

      {groups.length === 0 ? (
        <Empty
          icon={<Shirt size={34} aria-hidden />}
          title="No hero skins installed"
          actions={
            <Button variant="primary" onClick={() => browseFor("")}>
              Browse skins on GameBanana
            </Button>
          }
        >
          Skins you install appear here, grouped by hero.
        </Empty>
      ) : (
        <div className="hero-grid">
          {groups.map((group) => {
            const active = group.active[0] ?? null;
            return (
              <button key={group.key} type="button" className={`hero-card${active ? " has-skin" : ""}`} onClick={() => setOpen(group.key)}>
                <Thumb
                  src={active?.thumbnail ?? group.hero?.card ?? group.hero?.icon}
                  alt=""
                  blur={!!active?.nsfw && nsfwMode !== "show"}
                  className="hero-art"
                />
                <span className="hero-card-body">
                  <span className="hero-name">{group.name}</span>
                  <span className="muted small truncate">{active ? active.name : "Default look"}</span>
                  <span className="row">
                    <Badge tone={active ? "accent" : "muted"}>{plural(group.skins.length, "skin")}</Badge>
                    {group.active.length > 1 && (
                      <Badge tone="warning" title="More than one skin is enabled; the top one in the Mods Library is used">
                        {group.active.length} enabled
                      </Badge>
                    )}
                  </span>
                </span>
              </button>
            );
          })}
        </div>
      )}

      {without.length > 0 && (
        <section>
          <h2>Heroes without a skin</h2>
          <div className="chip-list">
            {without.map((hero) => (
              <button key={hero.id} type="button" className="chip" title={`Show ${hero.name} skins in the Mods Store`} onClick={() => void browseHero(hero.name)}>
                {hero.icon && <img src={hero.icon} alt="" loading="lazy" />}
                {hero.name}
              </button>
            ))}
          </div>
        </section>
      )}

      {current && (
        <Modal
          size="md"
          title={`${current.name} · choose a skin`}
          onClose={() => setOpen(null)}
          footer={
            <>
              <Button variant="ghost" icon={<Compass size={15} aria-hidden />} onClick={() => void browseHero(current.name)}>
                Find more for {current.name}
              </Button>
              <span className="grow" />
              <Button variant="primary" onClick={() => setOpen(null)}>
                Done
              </Button>
            </>
          }
        >
          <ul className="skin-options">
            <li>
              <button type="button" className={current.active.length === 0 ? "active" : ""} disabled={busy} onClick={() => void select(current.name, null)}>
                <Thumb src={current.hero?.card ?? current.hero?.icon} alt="" className="skin-thumb" />
                <span className="grow">
                  <strong>Default look</strong>
                  <span className="muted small">No skin mod for this hero</span>
                </span>
                {current.active.length === 0 && <Check size={18} aria-hidden />}
              </button>
            </li>
            {current.skins.map((skin) => {
              const selected = current.active[0]?.id === skin.id;
              return (
                <li key={skin.id}>
                  <button type="button" className={selected ? "active" : ""} disabled={busy} onClick={() => void select(current.name, skin.id)}>
                    <Thumb src={skin.thumbnail} alt="" blur={skin.nsfw && nsfwMode !== "show"} className="skin-thumb" />
                    <span className="grow">
                      <strong>{skin.name}</strong>
                      <span className="muted small">{skin.author ? `by ${skin.author}` : "Local mod"}</span>
                    </span>
                    {selected && <Check size={18} aria-hidden />}
                  </button>
                </li>
              );
            })}
          </ul>
        </Modal>
      )}
    </div>
  );
}
