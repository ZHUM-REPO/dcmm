// How the status looks in Discord: the pictures, the lines, the buttons and
// the list of a server's members. What it shows comes from the code that
// makes the real one.

import { Gamepad2 } from "lucide-react";
import type { DiscordPicture, DiscordShown, Hero } from "../lib/types";
import { Logo } from "./Logo";
import { Thumb } from "./ui";

const PROGRAM = "Deadlock Custom Mod Manager";

function Shot({ picture, text, size, hero, gamePicture }: { picture: DiscordPicture; text: string | null; size: number; hero: Hero | undefined; gamePicture: string }) {
  const portrait = hero?.card ?? hero?.icon;
  const source = picture.kind === "link" ? picture.link : picture.kind === "game" ? gamePicture : picture.kind === "hero" ? portrait : null;
  return (
    <span className="discord-shot" data-picture={picture.kind} title={text ?? undefined}>
      {picture.kind === "logo" ? <Logo size={size} /> : source ? <Thumb src={source} alt={text ?? ""} /> : <Gamepad2 size={Math.round(size / 2)} aria-hidden />}
    </span>
  );
}

export function DiscordCard({ shown, hero, gamePicture }: { shown: DiscordShown; hero: Hero | undefined; gamePicture: string }) {
  const beside = shown.inList === "top" ? shown.top : shown.inList === "bottom" ? shown.bottom : PROGRAM;
  return (
    <div className="discord-look" role="group" aria-label="How it looks in Discord">
      <div className="discord-card">
        <span className="discord-picture">
          <Shot picture={shown.large} text={shown.largeText} size={64} hero={hero} gamePicture={gamePicture} />
          {shown.small.kind !== "none" && (
            <span className="discord-small">
              <Shot picture={shown.small} text={shown.smallText} size={22} hero={hero} gamePicture={gamePicture} />
            </span>
          )}
        </span>
        <span className="discord-said">
          <strong className="truncate">{PROGRAM}</strong>
          <span className="truncate" title={shown.top ?? undefined}>
            {shown.top ?? ""}
          </span>
          <span className="truncate" title={shown.bottom ?? undefined}>
            {shown.bottom ?? ""}
          </span>
          <span className="discord-time">12:34</span>
        </span>
        {shown.buttons.map((button) => (
          <span key={button.label + button.link} className="discord-button truncate" title={button.link}>
            {button.label}
          </span>
        ))}
      </div>
      <p className="discord-member small muted">
        In the list of members: <span className="discord-beside">Playing {beside}</span>
      </p>
    </div>
  );
}
