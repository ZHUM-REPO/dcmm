import { useState } from "react";

/** A Steam account's picture; its first letters where there is none. */
export function Avatar({ player, size }: { player: { name: string; avatar: string | null }; size: number }) {
  const [failed, setFailed] = useState<string | null>(null);
  const style = { width: size, height: size, fontSize: Math.round(size * 0.38) };
  if (player.avatar && failed !== player.avatar) {
    return <img className="avatar" style={style} src={player.avatar} alt="" onError={() => setFailed(player.avatar)} />;
  }
  return (
    <span className="avatar avatar-letters" style={style} aria-hidden>
      {player.name.trim().slice(0, 2).toUpperCase() || "?"}
    </span>
  );
}
