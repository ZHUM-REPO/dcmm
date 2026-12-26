import { AudioLines, Check, Compass, Images, Paintbrush, Shirt, Shuffle, Sparkles, Square, SquareCheck } from "lucide-react";
import { useMemo, useState } from "react";
import { PreviewButton, PreviewIcon } from "../components/ModelPreview";
import { ShuffleDialog } from "../components/ShuffleDialog";
import { Badge, Button, Empty, Modal, Notice, PageHead, Thumb, Toggle } from "../components/ui";
import { api } from "../lib/api";
import { heroKey, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { OWN_LOOK } from "../lib/shuffle";
import type { Hero, InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { activeProfile, isSkin } from "../store/selectors";
import { ModThumb } from "../components/ModThumb";
import { pictureOf } from "../lib/covers";

interface HeroGroup {
  key: string;
  name: string;
  hero: Hero | null;
  skins: InstalledMod[];
  /** Enabled skins, highest priority first. */
  active: InstalledMod[];
  /** Mods for this hero that are no skins: voice lines, effects and so on. */
  others: InstalledMod[];
  /** How many of them are on. */
  othersOn: number;
}

/** What a mod that is no skin is called next to its name. */
const KIND: Record<string, string> = { sound: "Sounds", hud: "HUD", map: "Map", effects: "Effects", gameplay: "Gameplay", other: "Other" };

export function Skins() {
  const library = useApp((s) => s.library);
  const busy = useApp((s) => s.busy.skin);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  const covers = useApp((s) => s.covers) ?? {};
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const browseFor = useApp((s) => s.browseFor);
  const browseHero = useApp((s) => s.browseHero);
  const showInstalled = useApp((s) => s.showInstalled);
  const showPreview = useApp((s) => s.showPreview);
  const [open, setOpen] = useState<string | null>(null);
  /** Choosing the hero whose own look, pictures or sounds are changed. */
  const [picking, setPicking] = useState<"colors" | "effects" | "pictures" | "sounds" | null>(null);
  const showPictures = useApp((s) => s.showPictures);
  const showSounds = useApp((s) => s.showSounds);
  const showEffects = useApp((s) => s.showEffects);
  const names = useApp((s) => s.boot?.heroNames);

  // Portraits are a nicety; the page works without the Deadlock API.
  const heroes = useAsync(() => api.getHeroes(), [], "hero list");

  const { groups, unassigned } = useMemo(() => {
    const profile = activeProfile(library);
    const order = new Map(profile.entries.map((e, index) => [e.modId, { index, enabled: e.enabled }]));
    const byKey = new Map<string, HeroGroup>();
    const apiHeroes = new Map((heroes.data ?? []).map((h) => [heroKey(h.name), h]));
    const unassigned: InstalledMod[] = [];
    for (const mod of library.mods) {
      if (!mod.hero) {
        if (isSkin(mod)) unassigned.push(mod);
        continue;
      }
      const key = heroKey(mod.hero);
      const group = byKey.get(key) ?? { key, name: apiHeroes.get(key)?.name ?? mod.hero, hero: apiHeroes.get(key) ?? null, skins: [], active: [], others: [], othersOn: 0 };
      (isSkin(mod) ? group.skins : group.others).push(mod);
      byKey.set(key, group);
    }
    const byOrder = (a: InstalledMod, b: InstalledMod) => (order.get(a.id)?.index ?? 1e9) - (order.get(b.id)?.index ?? 1e9);
    for (const group of byKey.values()) {
      group.skins.sort(byOrder);
      group.others.sort(byOrder);
      group.active = group.skins.filter((m) => order.get(m.id)?.enabled);
      group.othersOn = group.others.filter((m) => order.get(m.id)?.enabled).length;
    }
    const groups = [...byKey.values()].sort((a, b) => a.name.localeCompare(b.name));
    return { groups, unassigned };
  }, [library, heroes.data]);

  const without = (heroes.data ?? []).filter((h) => !groups.some((g) => g.key === heroKey(h.name)));
  const current = groups.find((g) => g.key === open) ?? null;

  const toggleMod = useApp((s) => s.toggleMod);
  const several = useApp((s) => s.settings.skinsTogether);
  /** Where two of a hero's skins that are on change the same files, without
   *  what DCMM puts together. */
  const clashes = (group: HeroGroup) =>
    library.conflicts.filter((c) => !(c.combined && c.files === c.tables.length) && [c.winner, c.loser].every((id) => group.active.some((m) => m.id === id)));
  /** Puts a skin that is on above the hero's others: it counts where both change a file. */
  const putOnTop = async (id: string) => {
    const updated = await run("skin", () => api.addSkin(id, true));
    if (updated) setLibrary(updated);
  };
  const toast = useApp((s) => s.toast);
  // The skins that take turns at every modded launch, by hero.
  const shuffle = useAsync(() => api.shuffleGet(), [], "skin shuffle");
  const [shuffling, setShuffling] = useState(false);
  const shuffled = (group: HeroGroup) => (shuffle.data?.heroes[group.key] ?? []).filter((id) => id === OWN_LOOK || group.skins.some((s) => s.id === id));
  const setShuffle = async (group: HeroGroup, ids: string[]) => {
    const saved = await run("shuffle", () => api.shuffleSet(group.name, ids));
    if (!saved) return;
    shuffle.setData(saved);
    if (ids.length === 1) toast("info", `A shuffle needs two looks to choose from, so ${group.name}'s is off.`);
  };
  const isOn = (mod: InstalledMod) => activeProfile(library).entries.some((e) => e.modId === mod.id && e.enabled);
  const select = async (hero: string, modId: string | null) => {
    const updated = await run("skin", () => api.selectHeroSkin(hero, modId));
    if (updated) setLibrary(updated);
  };

  return (
    <div className="page-inner">
      <PageHead
        title="Hero Skins"
        sub={
          several
            ? "Switch a hero's skins on and off, one or several at once. When two get in each other's way, DCMM says so before both are on."
            : "Choose one look per hero. Picking a skin enables it and switches the hero's other skins off. A hero's other mods, such as voice lines, are listed with it."
        }
        actions={
          <>
            <Button data-hint="hero-own" icon={<Paintbrush size={15} aria-hidden />} title="Change a hero's own look, without a skin: other colors, parts taken off" onClick={() => setPicking("colors")}>
              Hero look
            </Button>
            <Button data-hint="hero-own" icon={<Sparkles size={15} aria-hidden />} title="Give a hero's abilities and weapon other colors" onClick={() => setPicking("effects")}>
              Hero effects
            </Button>
            <Button data-hint="hero-own" icon={<Images size={15} aria-hidden />} title="Card, portrait, minimap icon and more: pictures of your own for a hero" onClick={() => setPicking("pictures")}>
              Hero pictures
            </Button>
            <Button data-hint="hero-own" icon={<AudioLines size={15} aria-hidden />} title="Abilities, weapon, steps and voice: sounds of your own for a hero, or none" onClick={() => setPicking("sounds")}>
              Hero sounds
            </Button>
            {groups.some((g) => g.skins.length > 0) && (
              <Button icon={<Shuffle size={15} aria-hidden />} title="Another skin at every modded launch, for as many heroes as you like" onClick={() => setShuffling(true)}>
                Shuffle
              </Button>
            )}
            <Button variant="primary" icon={<Compass size={15} aria-hidden />} onClick={() => browseFor("")}>
              Find skins
            </Button>
          </>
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

      {shuffling && shuffle.data && (
        <ShuffleDialog heroes={groups.filter((g) => g.skins.length > 0)} shuffles={shuffle.data.heroes} onChange={(heroes) => shuffle.setData({ heroes })} onClose={() => setShuffling(false)} />
      )}

      {groups.length === 0 ? (
        <Empty
          icon={<Shirt size={34} aria-hidden />}
          title="No mods for a hero installed"
          actions={
            <Button variant="primary" onClick={() => browseFor("")}>
              Browse skins on GameBanana
            </Button>
          }
        >
Skins and other mods made for one hero appear here, grouped by hero.
        </Empty>
      ) : (
        <div className="hero-grid">
          {groups.map((group) => {
            const active = group.active[0] ?? null;
            return (
              <button key={group.key} type="button" className={`hero-card${active ? " has-skin" : ""}`} onClick={() => setOpen(group.key)}>
                <Thumb
                  src={(active && pictureOf(active, covers)) ?? group.hero?.card ?? group.hero?.icon}
                  alt=""
                  blur={!!active?.nsfw && nsfwMode !== "show"}
                  className="hero-art"
                />
                <span className="hero-card-body">
                  <span className="hero-name">{group.name}</span>
                  <span className="muted small truncate">{active ? (several && group.active.length > 1 ? `${active.name} + ${group.active.length - 1} more` : active.name) : "Default look"}</span>
                  <span className="row">
                    {group.skins.length > 0 && <Badge tone={active ? "accent" : "muted"}>{plural(group.skins.length, "skin")}</Badge>}
                    {group.others.length > 0 && (
                      <Badge tone={group.othersOn > 0 ? "accent" : "muted"} title={`Other mods for ${group.name}: ${group.others.map((m) => m.name).join(", ")}`}>
                        {plural(group.others.length, "other mod")}
                      </Badge>
                    )}
                    {shuffled(group).length > 0 && (
                      <Badge tone="info" title={`Another of ${shuffled(group).length} looks at every modded launch`}>
                        <Shuffle size={11} aria-hidden /> shuffle
                      </Badge>
                    )}
                    {several && clashes(group).length > 0 && (
                      <Badge tone="warning" title="Two skins that are on change the same files. Open the hero to choose which one counts">
                        clash
                      </Badge>
                    )}
                    {group.active.length > 1 && !several && (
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
          <h2>Heroes without a mod</h2>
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

      {picking && (
        <Modal size="md" title="Which hero?" onClose={() => setPicking(null)}>
          <p className="faint small">
            {picking === "colors"
              ? 'Its own look is shown in 3D. The colors you change and the parts you hide become a skin. To change a skin you have, use "Change look" on that mod.'
              : picking === "effects"
                ? "Give the hero's abilities and weapon other colors, all of them or each its own. They become a mod that works with any skin."
                : picking === "pictures"
                  ? "Choose pictures of your own for its card, its icons and the rest. They become a mod that stays on whichever skin you use."
                  : "Hear what the hero sounds like, and put your own sounds or silence in place of any of it. They become a mod."}
          </p>
          <div className="chip-list">
            {(heroes.data?.length ? heroes.data.map((h) => ({ name: h.name, icon: h.icon })) : (names ?? []).map((name) => ({ name, icon: null })))
              .sort((a, b) => a.name.localeCompare(b.name))
              .map((hero) => (
                <button
                  key={hero.name}
                  type="button"
                  className="chip"
                  onClick={() => {
                    setPicking(null);
                    if (picking === "colors") showPreview({ hero: hero.name, colors: true });
                    else if (picking === "pictures") showPictures({ hero: hero.name });
                    else if (picking === "effects") showEffects({ hero: hero.name });
                    else showSounds({ hero: hero.name });
                  }}
                >
                  {hero.icon && <img src={hero.icon} alt="" loading="lazy" />}
                  {hero.name}
                </button>
              ))}
          </div>
        </Modal>
      )}

      {current && (
        <Modal
          size="md"
          title={current.skins.length > 0 ? `${current.name} · ${several ? "skins" : "choose a skin"}` : `${current.name} · mods`}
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
          {current.skins.length === 0 && <p className="faint small">No skin for {current.name} is installed.</p>}
          <ul className="skin-options" hidden={current.skins.length === 0}>
            <li>
              <button type="button" className={current.active.length === 0 ? "active" : ""} disabled={busy} onClick={() => void select(current.name, null)}>
                <Thumb src={current.hero?.card ?? current.hero?.icon} alt="" className="skin-thumb" />
                <span className="grow">
                  <strong>Default look</strong>
                  <span className="muted small">No skin mod for this hero</span>
                </span>
                {current.active.length === 0 && <Check size={18} aria-hidden />}
              </button>
              <PreviewIcon label={`Look at ${current.name} without mods in 3D`} onOpen={() => showPreview({ hero: current.name })} />
              {shuffled(current).length > 0 && (
                <label className="shuffle-tick" title="Takes part in the shuffle">
                  <input
                    type="checkbox"
                    aria-label="The default look takes part in the shuffle"
                    checked={shuffled(current).includes(OWN_LOOK)}
                    onChange={(e) => void setShuffle(current, e.target.checked ? [...shuffled(current), OWN_LOOK] : shuffled(current).filter((id) => id !== OWN_LOOK))}
                  />
                  <Shuffle size={13} aria-hidden />
                </label>
              )}
            </li>
            {current.skins.map((skin) => {
              const selected = several ? current.active.some((m) => m.id === skin.id) : current.active[0]?.id === skin.id;
              const turns = shuffled(current);
              return (
                <li key={skin.id}>
                  <button
                    type="button"
                    className={selected ? "active" : ""}
                    aria-pressed={several ? selected : undefined}
                    disabled={busy}
                    onClick={() => void (several ? toggleMod(skin.id, !selected) : select(current.name, skin.id))}
                  >
                    <ModThumb mod={skin} alt="" blur={skin.nsfw && nsfwMode !== "show"} className="skin-thumb" />
                    <span className="grow">
                      <strong>{skin.name}</strong>
                      <span className="muted small">{skin.recolored ? `Made from ${skin.recolored.from === null ? "the default look" : skin.recolored.fromName}` : skin.author ? `by ${skin.author}` : "Local mod"}</span>
                    </span>
                    {several ? selected ? <SquareCheck size={19} aria-hidden /> : <Square size={19} className="faint" aria-hidden /> : selected && <Check size={18} aria-hidden />}
                  </button>
                  <PreviewButton mod={skin} small />
                  {turns.length > 0 && (
                    <label className="shuffle-tick" title="Takes part in the shuffle">
                      <input
                        type="checkbox"
                        aria-label={`${skin.name} takes part in the shuffle`}
                        checked={turns.includes(skin.id)}
                        onChange={(e) => void setShuffle(current, e.target.checked ? [...turns, skin.id] : turns.filter((id) => id !== skin.id))}
                      />
                      <Shuffle size={13} aria-hidden />
                    </label>
                  )}
                </li>
              );
            })}
          </ul>
          {clashes(current).map((clash) => {
            const [winner, loser] = [clash.winner, clash.loser].map((id) => current.active.find((m) => m.id === id)!);
            return (
              <Notice
                key={`${clash.winner} ${clash.loser}`}
                tone="warning"
                actions={
                  <Button size="sm" disabled={busy} title={`Moves "${loser!.name}" above "${winner!.name}" in the load order`} onClick={() => void putOnTop(loser!.id)}>
                    Show the other one
                  </Button>
                }
              >
                "{winner!.name}" and "{loser!.name}" both change {plural(clash.files, "file")}. There the game shows "{winner!.name}".
              </Notice>
            );
          })}
          {current.skins.length >= 1 && (
            <div className="field field-inline shuffle-field">
              <span className="field-text">
                <span className="field-label">Shuffle</span>
                <span className="field-hint">
                  {current.skins.length >= 2 ? '"Launch modded" puts another of the ticked skins on every time.' : '"Launch modded" changes between this skin and Deadlock\'s own look.'}
                </span>
              </span>
              <Toggle
                checked={shuffled(current).length > 0}
                label={`Shuffle the skins of ${current.name} at every launch`}
                onChange={(on) => void setShuffle(current, on ? [...current.skins.map((s) => s.id), ...(current.skins.length === 1 ? [OWN_LOOK] : [])] : [])}
              />
            </div>
          )}
          {current.others.length > 0 && (
            <>
              <h3>Other mods for {current.name}</h3>
              <p className="faint small">Not skins: they stay on or off whichever skin you pick.</p>
              <ul className="hero-others">
                {current.others.map((mod) => (
                  <li key={mod.id}>
                    <ModThumb mod={mod} alt="" blur={mod.nsfw && nsfwMode !== "show"} className="skin-thumb" />
                    <span className="grow">
                      <button type="button" className="link" onClick={() => showInstalled(mod.id)}>
                        {mod.name}
                      </button>
                      <span className="muted small">
                        {KIND[mod.kind] ?? "Other"}
                        {mod.author ? ` · by ${mod.author}` : " · local mod"}
                      </span>
                    </span>
                    <PreviewButton mod={mod} small />
                    <Toggle checked={isOn(mod)} label={`Use ${mod.name}`} onChange={(enabled) => void toggleMod(mod.id, enabled)} />
                  </li>
                ))}
              </ul>
            </>
          )}
        </Modal>
      )}
    </div>
  );
}
