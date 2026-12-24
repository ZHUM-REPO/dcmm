// Settings > About: what DCMM is, what it relies on, its license, and the
// licenses of everything it ships.

import { ChevronDown, ChevronRight, ExternalLink, Scale, ScrollText, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import licenseText from "../../LICENSE?raw";
import { api } from "../lib/api";
import { logger } from "../lib/log";
import { useApp } from "../store/app";
import { Badge, Button, Modal, Notice, Spinner } from "./ui";

const REPOSITORY = "https://github.com/ZHUM-REPO/dcmm";

/** Who DCMM relies on, with where to find them. */
const CREDITS: { name: string; what: string; url: string }[] = [
  { name: "GameBanana", what: "The mods, their pictures and the downloads. Mods are made by their authors.", url: "https://gamebanana.com/games/20948" },
  { name: "Deadlock API", what: "Heroes, patch notes and match statistics, a community project.", url: "https://deadlock-api.com/" },
  { name: "Deadlock Mod Manager", what: "DCMM follows its features. It is a separate project; no code, name or artwork is shared.", url: "https://deadlockmods.app/" },
  { name: "Tauri", what: "The framework this desktop app is built with.", url: "https://tauri.app/" },
  { name: "React", what: "The interface.", url: "https://react.dev/" },
];

interface Notices {
  packages: { name: string; version: string; kind: "rust" | "js" | "code"; license: string; url: string; texts: number[] }[];
  texts: string[];
}

/** Everything DCMM ships, with each package's own license text. */
function ThirdParty({ onClose }: { onClose: () => void }) {
  const [data, setData] = useState<Notices | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  useEffect(() => {
    // A large file that is only needed here.
    import("../assets/third-party.json")
      .then((module) => setData(module.default as unknown as Notices))
      .catch((e: unknown) => {
        logger.error("the third-party notices could not be loaded", e);
        setFailed(e instanceof Error ? e.message : String(e));
      });
  }, []);
  const needle = filter.trim().toLowerCase();
  const shown = useMemo(() => (data?.packages ?? []).filter((p) => `${p.name} ${p.license}`.toLowerCase().includes(needle)), [data, needle]);

  return (
    <Modal size="lg" title="Third-party notices" onClose={onClose}>
      <p className="muted small">DCMM is built from these open-source packages. Each one keeps its own license; a click shows its text.</p>
      {failed ? (
        <Notice tone="danger">The notices could not be loaded: {failed}</Notice>
      ) : !data ? (
        <Spinner label="Loading..." />
      ) : (
        <>
          <div className="search-box">
            <Search size={14} aria-hidden />
            <input className="input" type="search" aria-label="Search packages" placeholder={`Search ${data.packages.length} packages by name or license`} value={filter} onChange={(e) => setFilter(e.target.value)} />
          </div>
          {shown.length === 0 && <p className="faint small">No package matches.</p>}
          <ul className="package-list">
            {shown.map((p) => {
              const key = `${p.kind}:${p.name}@${p.version}`;
              const showing = open === key;
              return (
                <li key={key}>
                  <button type="button" className="package-row" aria-expanded={showing} onClick={() => setOpen(showing ? null : key)}>
                    {showing ? <ChevronDown size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />}
                    <strong>{p.name}</strong>
                    <span className="faint small">{p.version}</span>
                    <span className="grow" />
                    <Badge>{p.license}</Badge>
                  </button>
                  {showing && (
                    <div className="package-text">
                      <button type="button" className="link small" onClick={() => void api.openExternal(p.url)}>
                        {p.url}
                      </button>
                      {p.texts.length === 0 && <p className="faint small">This package ships no license file of its own. Its license is {p.license}; see its page.</p>}
                      {p.texts.map((index) => (
                        <pre key={index}>{data.texts[index]}</pre>
                      ))}
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        </>
      )}
    </Modal>
  );
}

export function About() {
  const boot = useApp((s) => s.boot);
  const [license, setLicense] = useState(false);
  const [notices, setNotices] = useState(false);
  return (
    <>
      <p>
        <strong>Deadlock Custom Mod Manager</strong> {boot && `v${boot.version}`} <span className="faint">({boot?.platform})</span>
      </p>
      <p className="muted small">
        An unofficial, community tool. Not affiliated with or endorsed by Valve, GameBanana or any other mod manager. Deadlock is a trademark of Valve Corporation. Mods are third-party content: they are made by their authors, and
        DCMM neither reviews nor endorses them.
      </p>
      <p className="muted small">
        Mods only change what you see and hear on your own machine. Use them at your own judgement and remove them if the game misbehaves after an update ("Launch without mods" is the quick test).
      </p>
      {!boot?.rarSupported && <Badge tone="warning">Built without .rar support</Badge>}

      <h3>Thanks to</h3>
      <ul className="backup-list credit-list">
        {CREDITS.map((c) => (
          <li key={c.name}>
            <div className="grow">
              <strong>{c.name}</strong>
              <div className="faint small">{c.what}</div>
            </div>
            <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} aria-label={`Open the page of ${c.name}`} onClick={() => void api.openExternal(c.url)}>
              Visit
            </Button>
          </li>
        ))}
      </ul>

      <h3>License</h3>
      <p className="muted small">DCMM is free software under the MIT license, and its source code is public. It is built from open-source packages that keep their own licenses.</p>
      <div className="row wrap">
        <Button icon={<Scale size={15} aria-hidden />} onClick={() => setLicense(true)}>
          DCMM's license
        </Button>
        <Button icon={<ScrollText size={15} aria-hidden />} onClick={() => setNotices(true)}>
          Third-party notices
        </Button>
        <Button variant="ghost" icon={<ExternalLink size={15} aria-hidden />} onClick={() => void api.openExternal(REPOSITORY)}>
          Source code
        </Button>
      </div>
      {license && (
        <Modal size="md" title="DCMM's license" onClose={() => setLicense(false)}>
          <pre className="license-text">{licenseText.trim()}</pre>
        </Modal>
      )}
      {notices && <ThirdParty onClose={() => setNotices(false)} />}
    </>
  );
}
