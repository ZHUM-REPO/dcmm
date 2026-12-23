import { ExternalLink, LogOut, Sparkles, UserRound } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { useApp } from "../store/app";
import { Avatar } from "./Avatar";

/** The connected Steam account at the right of the title bar: a menu with
 *  the profile, the Steam page and Disconnect. Without an account it leads
 *  to the page that connects one. */
export function PlayerButton() {
  const player = useApp((s) => s.player);
  const page = useApp((s) => s.page);
  const navigate = useApp((s) => s.navigate);
  const disconnect = useApp((s) => s.disconnectPlayer);
  const signingIn = useApp((s) => s.steamSigningIn);
  const showWrapped = useApp((s) => s.showWrapped);
  const [open, setOpen] = useState(false);
  const boxRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!boxRef.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  if (!player) {
    return (
      <button
        type="button"
        className={`player-button empty${page === "player" ? " active" : ""}`}
        aria-label="Your player profile"
        title={signingIn ? "Waiting for Steam's sign-in page" : "Your player profile: connect your Steam account"}
        onClick={() => navigate("player")}
      >
        <UserRound size={15} aria-hidden />
      </button>
    );
  }

  const item = (label: string, icon: React.ReactNode, act: () => void) => (
    <button
      type="button"
      role="menuitem"
      className="menu-item"
      onClick={() => {
        setOpen(false);
        act();
      }}
    >
      <span className="menu-check">{icon}</span>
      {label}
    </button>
  );

  return (
    <div className="player-box" ref={boxRef}>
      <button
        type="button"
        className={`player-button${page === "player" ? " active" : ""}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={`Your player profile: ${player.name}`}
        title={player.name}
        onClick={() => setOpen((v) => !v)}
      >
        <Avatar player={player} size={26} />
      </button>
      {open && (
        <div className="menu player-menu" role="menu">
          <div className="player-menu-head">
            <Avatar player={player} size={38} />
            <div className="grow">
              <strong className="truncate">{player.name}</strong>
              <div className="faint small">Account {player.accountId}</div>
            </div>
          </div>
          <div className="menu-sep" />
          {item("Your profile", <UserRound size={14} aria-hidden />, () => navigate("player"))}
          {item("Deadlock Wrapped", <Sparkles size={14} aria-hidden />, () => showWrapped(true))}
          {item("Steam page", <ExternalLink size={14} aria-hidden />, () => void api.openExternal(steamPage(player.accountId)))}
          <div className="menu-sep" />
          {item("Disconnect", <LogOut size={14} aria-hidden />, () => void disconnect())}
        </div>
      )}
    </div>
  );
}

/** The Steam profile page of an account id. */
export function steamPage(accountId: number): string {
  return `https://steamcommunity.com/profiles/${BigInt(accountId) + 76561197960265728n}`;
}
