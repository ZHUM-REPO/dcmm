// How far mods are on their way into the library: those of the game's folder,
// or of another mod manager. Big ones on a slow drive take a while.

import { formatBytes } from "../lib/format";
import { useApp } from "../store/app";
import { Progress } from "./ui";

export function TakingProgress() {
  const taking = useApp((s) => s.taking);
  if (!taking) return null;
  const { step, done, of, bytes, total } = taking;
  const files = step === "files";
  const part = files ? bytes / Math.max(1, total) : done / Math.max(1, of);
  return (
    <div className="taking">
      <Progress value={part} />
      <span className="small faint">
        {files ? "Adding to the library" : "Comparing with the game's own files"}: {Math.min(done + 1, of)} of {of}
        {files && ` · ${formatBytes(bytes)} of ${formatBytes(total)}`}. You can go on meanwhile.
      </span>
    </div>
  );
}
