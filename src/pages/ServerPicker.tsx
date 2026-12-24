// Where Deadlock may look for servers: Valve's places by region, with the way
// to each, and blocks for them in Windows' firewall. Nothing changes until
// "Apply", which makes Windows ask for permission.

import { Globe, History, RefreshCw, Save, Search, ShieldBan, ShieldCheck, Timer, X } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { Badge, Button, Empty, Modal, Notice, PageHead, Spinner, Toggle } from "../components/ui";
import { formatDate, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { RelayPlace, RelayPlaces, RelayRegion, ServerPreset } from "../lib/types";
import { useApp } from "../store/app";
import { blockedNow, isBlocked, type PlaceSort, useRelays } from "../store/relays";

const REGIONS: { id: RelayRegion; name: string }[] = [
  { id: "europe", name: "Europe" },
  { id: "middleEast", name: "Middle East" },
  { id: "africa", name: "Africa" },
  { id: "asia", name: "Asia" },
  { id: "china", name: "China" },
  { id: "oceania", name: "Oceania" },
  { id: "northAmerica", name: "North America" },
  { id: "southAmerica", name: "South America" },
  { id: "other", name: "Other places" },
];

const LIMITS = [50, 75, 100, 150, 200];

const NETWORKS = { private: "private networks, such as the one at home", public: "public networks", domain: "the network of an organisation" } as const;

/** Good, usable, far; the number itself is always shown as well. */
const pingTone = (ms: number) => (ms < 60 ? "good" : ms < 120 ? "fair" : "far");

function Ping({ ms, measuring }: { ms: number | null | undefined; measuring: boolean }) {
  if (ms === undefined) return <span className="faint">{measuring ? "…" : "–"}</span>;
  if (ms === null)
    return (
      <span className="faint" title="No answer to a ping. Some places never answer one.">
        no answer
      </span>
    );
  return (
    <span className={`relay-ms relay-${pingTone(ms)}`}>
      <i aria-hidden />
      <span>{ms} ms</span>
    </span>
  );
}

function PlaceRow({ place, blocked, disabled, onChange }: { place: RelayPlace; blocked: boolean; disabled: boolean; onChange: (blocked: boolean) => void }) {
  const ms = useRelays((s) => s.pings[place.code]);
  const measuring = useRelays((s) => s.measuring);
  const matches = useRelays((s) => s.played[place.code] ?? 0);
  const changes = blocked !== isBlocked(place);
  return (
    <li className={`relay-row${blocked ? " blocked" : ""}${changes ? " changes" : ""}`} data-code={place.code}>
      <span className="relay-name">
        {place.name} <span className="faint small">{place.code}</span>
      </span>
      <span className="relay-matches muted small" title="Your matches here in the last three months">
        {matches > 0 && plural(matches, "match", "matches")}
      </span>
      <span className="relay-ping">
        <Ping ms={ms} measuring={measuring} />
      </span>
      <span className="relay-state">
        {changes ? (
          <Badge tone="accent">{blocked ? "Will be blocked" : "Will be opened"}</Badge>
        ) : place.block === "outdated" ? (
          <Badge tone="warning" title="The block misses some of this place's relays.">
            Block is outdated
          </Badge>
        ) : place.block === "blocker" ? (
          <Badge title="Blocked by the Deadlock Server Blocker, for every program">By the Server Blocker</Badge>
        ) : blocked ? (
          <Badge tone="danger">Blocked</Badge>
        ) : null}
      </span>
      <Toggle checked={!blocked} disabled={disabled} label={`Deadlock may use ${place.name}`} onChange={(open) => onChange(!open)} />
    </li>
  );
}

function RegionCard({ name, places, wanted, disabled }: { name: string; places: RelayPlace[]; wanted: Set<string>; disabled: boolean }) {
  const choose = useRelays((s) => s.choose);
  const blocked = places.filter((p) => wanted.has(p.code)).length;
  const all = (block: boolean) => {
    const next = new Set(wanted);
    for (const place of places) {
      if (block) next.add(place.code);
      else next.delete(place.code);
    }
    choose(next);
  };
  return (
    <section className="card relay-region" aria-label={name}>
      <header className="row">
        <h2>{name}</h2>
        <span className="muted small grow">
          {plural(places.length, "place")}
          {blocked > 0 && ` · ${blocked === places.length ? "all blocked" : `${blocked} blocked`}`}
        </span>
        {blocked > 0 && (
          <Button size="sm" variant="ghost" disabled={disabled} onClick={() => all(false)}>
            Open all
          </Button>
        )}
        {blocked < places.length && (
          <Button size="sm" icon={<ShieldBan size={14} />} disabled={disabled} onClick={() => all(true)}>
            Block {name === "Other places" ? "these" : name}
          </Button>
        )}
      </header>
      <ul>
        {places.map((place) => (
          <PlaceRow
            key={place.code}
            place={place}
            blocked={wanted.has(place.code)}
            disabled={disabled}
            onChange={(block) => {
              const next = new Set(wanted);
              if (block) next.add(place.code);
              else next.delete(place.code);
              choose(next);
            }}
          />
        ))}
      </ul>
    </section>
  );
}

/** Ready-made and own choices; none of them is applied by itself. */
function Presets({ data, wanted, disabled }: { data: RelayPlaces; wanted: Set<string>; disabled: boolean }) {
  const { choose, pings, played } = useRelays();
  const presets = useApp((s) => s.settings.serverPresets);
  const saveSettings = useApp((s) => s.saveSettings);
  const [naming, setNaming] = useState<string | null>(null);
  const measured = Object.keys(pings).length > 0;
  const upTo = (limit: number) => {
    logger.info(`server picker: only places up to ${limit} ms`);
    choose(new Set(data.places.filter((p) => (pings[p.code] ?? Number.POSITIVE_INFINITY) > limit).map((p) => p.code)));
  };
  const wherePlayed = data.places.some((p) => played[p.code]);
  const save = async (name: string) => {
    const preset: ServerPreset = { name: name.trim(), blocked: [...wanted].sort() };
    setNaming(null);
    logger.info(`server picker: the choice "${preset.name}" is saved (${preset.blocked.length} blocked)`);
    await saveSettings({ serverPresets: [...presets.filter((p) => p.name !== preset.name), preset] });
  };
  const known = new Set(data.places.map((p) => p.code));
  return (
    <div className="relay-presets row wrap">
      <Button size="sm" disabled={disabled || wanted.size === 0} onClick={() => choose(new Set())}>
        Open everything
      </Button>
      <select
        className="input input-sm"
        aria-label="Only places up to a ping"
        title={measured ? "Blocks every place that is further away or gives no answer" : "Measure the places first"}
        disabled={disabled || !measured}
        value=""
        onChange={(e) => upTo(Number(e.target.value))}
      >
        <option value="" disabled>
          Only places up to…
        </option>
        {LIMITS.map((limit) => (
          <option key={limit} value={limit}>
            {limit} ms
          </option>
        ))}
      </select>
      {wherePlayed && (
        <Button
          size="sm"
          icon={<History size={14} />}
          disabled={disabled}
          title="Blocks every place you had no match in during the last three months"
          onClick={() => choose(new Set(data.places.filter((p) => !played[p.code]).map((p) => p.code)))}
        >
          Only where I played
        </Button>
      )}
      {presets.map((preset) => (
        <span key={preset.name} className="relay-preset">
          <button type="button" disabled={disabled} title={`Blocks ${plural(preset.blocked.length, "place")}`} onClick={() => choose(new Set(preset.blocked.filter((code) => known.has(code))))}>
            {preset.name}
          </button>
          <button type="button" aria-label={`Delete "${preset.name}"`} title="Delete" onClick={() => void saveSettings({ serverPresets: presets.filter((p) => p.name !== preset.name) })}>
            <X size={13} aria-hidden />
          </button>
        </span>
      ))}
      {naming === null ? (
        <Button size="sm" variant="ghost" icon={<Save size={14} />} disabled={wanted.size === 0} onClick={() => setNaming("")}>
          Save this choice
        </Button>
      ) : (
        <form
          className="row"
          onSubmit={(e) => {
            e.preventDefault();
            if (naming.trim()) void save(naming);
          }}
        >
          <input className="input input-sm" aria-label="Name of the choice" placeholder="With friends" maxLength={40} autoFocus value={naming} onChange={(e) => setNaming(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setNaming(null)} />
          <Button size="sm" variant="primary" type="submit" disabled={!naming.trim()}>
            Save
          </Button>
        </form>
      )}
    </div>
  );
}

/** What stands in the way, or needs a hand. */
function Notices({ data, onApply }: { data: RelayPlaces; onApply: (blocked: Set<string>, takeOver: boolean) => void }) {
  const applying = useRelays((s) => s.applying);
  const load = useRelays((s) => s.load);
  const openSettings = useApp((s) => s.openSettings);
  const now = blockedNow(data);
  const outdated = data.places.filter((p) => p.block === "outdated").length;
  const blocker = data.places.filter((p) => p.block === "blocker").length;
  const off = data.firewallOff.flatMap((n) => (n === "all" ? [] : [NETWORKS[n]]));
  const notes: ReactNode[] = [];
  if (!data.supported) notes.push(<Notice key="os">Blocking is done by Windows' firewall, so on this PC the page only shows the places.</Notice>);
  if (data.supported && data.program === null)
    notes.push(
      <Notice key="game" tone="warning" actions={<Button onClick={() => openSettings("game")}>Open Settings</Button>}>
        Deadlock was not found. The blocks are for its program alone, so DCMM has to know where it is.
      </Notice>,
    );
  if (data.firewallOff.includes("all") || off.length > 0)
    notes.push(
      <Notice key="off" tone="warning">
        {data.firewallOff.includes("all") ? "Windows' firewall does not run on this PC, so blocks do nothing." : `Windows' firewall is off for ${off.join(" and ")}. Blocks do nothing there.`} Another firewall may have taken its place.
      </Notice>,
    );
  if (data.oldBecause)
    notes.push(
      <Notice key="old" tone="warning" actions={<Button onClick={() => void load(true)}>Try again</Button>}>
        Valve's list could not be loaded: {data.oldBecause} This is the one from {formatDate(data.fetched)}.
      </Notice>,
    );
  if (outdated > 0)
    notes.push(
      <Notice
        key="outdated"
        tone="warning"
        actions={
          <Button variant="primary" busy={applying} onClick={() => onApply(now, false)}>
            Update the blocks
          </Button>
        }
      >
        {plural(outdated, "block is", "blocks are")} outdated: Valve has added relays since, or Deadlock is in another folder now.
      </Notice>,
    );
  if (blocker > 0)
    notes.push(
      <Notice
        key="blocker"
        actions={
          <Button busy={applying} disabled={data.program === null} onClick={() => onApply(now, true)}>
            Take over
          </Button>
        }
      >
        {plural(blocker, "place is", "places are")} blocked by your Deadlock Server Blocker, for every program on this PC. DCMM can take {blocker === 1 ? "it" : "them"} over, for Deadlock alone.
      </Notice>,
    );
  if (data.leftOver > 0)
    notes.push(
      <Notice
        key="left"
        actions={
          <Button busy={applying} onClick={() => onApply(now, false)}>
            Clean up
          </Button>
        }
      >
        {plural(data.leftOver, "block is", "blocks are")} for places that Valve does not have any more.
      </Notice>,
    );
  return <>{notes}</>;
}

export function ServerPicker() {
  const relays = useRelays();
  const { data, error, loading, measuring, pings, draft, applying, text, region, sort, load, measure, loadPlayed, choose, apply } = relays;
  /** Asked while Deadlock runs. */
  const [asking, setAsking] = useState<{ blocked: Set<string>; takeOver: boolean } | null>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: once, when the page opens
  useEffect(() => {
    void load(false).then(() => {
      if (Object.keys(useRelays.getState().pings).length === 0) void measure();
    });
    void loadPlayed();
  }, []);

  const now = useMemo(() => (data ? blockedNow(data) : new Set<string>()), [data]);
  const wanted = draft ?? now;
  const toBlock = [...wanted].filter((code) => !now.has(code)).length;
  const toOpen = [...now].filter((code) => !wanted.has(code)).length;
  const everything = data !== null && wanted.size >= data.places.length;

  const groups = useMemo(() => {
    const far = (p: RelayPlace) => pings[p.code] ?? Number.POSITIVE_INFINITY;
    const said = text.trim().toLowerCase();
    const shown = (data?.places ?? []).filter((p) => (region === "all" || p.region === region) && (!said || `${p.name} ${p.code} ${REGIONS.find((r) => r.id === p.region)?.name}`.toLowerCase().includes(said)));
    const list = REGIONS.map((r) => ({ ...r, places: shown.filter((p) => p.region === r.id) })).filter((g) => g.places.length > 0);
    if (sort === "ping") {
      for (const g of list) g.places.sort((a, b) => far(a) - far(b) || a.name.localeCompare(b.name));
      list.sort((a, b) => far(a.places[0]!) - far(b.places[0]!));
    }
    return list;
  }, [data, pings, text, region, sort]);

  const nearest = useMemo(() => {
    const open = (data?.places ?? []).filter((p) => !wanted.has(p.code) && typeof pings[p.code] === "number");
    return open.sort((a, b) => pings[a.code]! - pings[b.code]!)[0];
  }, [data, pings, wanted]);

  const start = (blocked: Set<string>, takeOver: boolean) => {
    if (data?.running) setAsking({ blocked, takeOver });
    else void apply(blocked, takeOver);
  };
  const disabled = applying || !data?.supported || data.program === null;

  return (
    <div className="page-inner">
      <PageHead
        title="Server Picker"
        sub="Choose where Deadlock may look for servers. Other games are not touched."
        actions={
          <>
            <Button icon={<Timer size={16} />} busy={measuring} disabled={!data} onClick={() => void measure()}>
              Measure again
            </Button>
            <Button icon={<RefreshCw size={16} />} busy={loading} onClick={() => void load(true)}>
              Reload the list
            </Button>
          </>
        }
      />
      {!data && loading && <Spinner label="Asking Valve for its places…" />}
      {!data && error && (
        <Empty icon={<Globe size={40} />} title="Valve's list could not be loaded" actions={<Button onClick={() => void load(true)}>Try again</Button>}>
          {error}
        </Empty>
      )}
      {data && (
        <>
          <Notices data={data} onApply={start} />
          <div className="relay-sum row wrap">
            <span>
              <ShieldCheck size={16} aria-hidden /> {wanted.size === 0 ? `All ${data.places.length} places are open` : `${data.places.length - wanted.size} of ${data.places.length} places open`}
              {draft && <span className="muted"> after "Apply"</span>}
            </span>
            {nearest && (
              <span className="muted">
                Nearest open place: {nearest.name}, {pings[nearest.code]} ms
              </span>
            )}
            <span className="faint small">Valve's list of {formatDate(data.fetched)}</span>
          </div>
          <div className="toolbar">
            <div className="search-box">
              <Search size={14} aria-hidden />
              <input className="input" aria-label="Search places" placeholder="Search by city, country or code…" value={text} onChange={(e) => relays.set({ text: e.target.value })} />
            </div>
            <select className="input" aria-label="Region" value={region} onChange={(e) => relays.set({ region: e.target.value as RelayRegion | "all" })}>
              <option value="all">All regions</option>
              {REGIONS.filter((r) => data.places.some((p) => p.region === r.id)).map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
            </select>
            <select className="input" aria-label="Order" value={sort} onChange={(e) => relays.set({ sort: e.target.value as PlaceSort })}>
              <option value="name">By name</option>
              <option value="ping">Nearest first</option>
            </select>
          </div>
          <Presets data={data} wanted={wanted} disabled={disabled} />
          {groups.length === 0 ? (
            <Empty icon={<Globe size={40} />} title="No place matches" actions={<Button onClick={() => relays.set({ text: "", region: "all" })}>Show all</Button>} />
          ) : (
            groups.map((g) => <RegionCard key={g.id} name={g.name} places={g.places} wanted={wanted} disabled={disabled} />)
          )}
          <details className="card relay-about">
            <summary>What a block does, and what it cannot do</summary>
            <ul>
              <li>Deadlock measures the way to each of Valve's relays and is sent where it is short. Blocked relays do not answer Deadlock, so their place drops out.</li>
              <li>It is no guarantee: Valve decides where a match runs, and a party plays in one place for everybody. Friends who are close to a place you avoid should block it on their PC too.</li>
              <li>If a match cannot connect, open the places again. Block only as many as you need.</li>
              <li>Blocks stay until you open the places here, also while DCMM is closed. Windows asks for permission whenever they change, because firewall rules need an administrator.</li>
            </ul>
          </details>
          {draft && (
            <div className="relay-bar row" role="status">
              <span className="grow">
                {[toBlock > 0 && `${toBlock} to block`, toOpen > 0 && `${toOpen} to open`].filter(Boolean).join(", ")}
                <span className="muted small"> {everything ? "Leave at least one place open: Deadlock needs one." : "Windows will ask for permission."}</span>
              </span>
              <Button variant="ghost" disabled={applying} onClick={() => choose(null)}>
                Discard
              </Button>
              <Button variant="primary" busy={applying} disabled={everything || disabled} onClick={() => start(wanted, false)}>
                Apply
              </Button>
            </div>
          )}
        </>
      )}
      {asking && (
        <Modal
          title="Deadlock is running"
          size="sm"
          onClose={() => setAsking(null)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setAsking(null)}>
                Not now
              </Button>
              <Button
                variant="primary"
                onClick={() => {
                  setAsking(null);
                  void apply(asking.blocked, asking.takeOver);
                }}
              >
                Change it anyway
              </Button>
            </>
          }
        >
          <p>If you are in a match and block the place it runs through, you drop out of it. In the main menu it is fine.</p>
        </Modal>
      )}
    </div>
  );
}
