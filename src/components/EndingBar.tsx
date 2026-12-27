// The bar under the title bar after DCMM itself crashed, or while something in
// it broke: one click makes a report of it.

import { Bug } from "lucide-react";
import { formatDateTime } from "../lib/format";
import { useApp } from "../store/app";
import { Button } from "./ui";

export function EndingBar() {
  const ending = useApp((s) => s.ending);
  const report = useApp((s) => s.openReport);
  const answer = useApp((s) => s.answerEnding);
  if (!ending) return null;
  const when = formatDateTime(ending.at);
  const about = ending.message ?? "DCMM did not close as it should.";
  return (
    <div className="game-update-bar" role="status">
      <Bug size={15} aria-hidden />
      <p className="grow">
        {ending.wentOn && ending.page ? (
          <>
            <strong>DCMM's window crashed ({when}) and was opened again.</strong> Downloads and mods are not touched by that. With a report it can be repaired.
          </>
        ) : ending.wentOn ? (
          <>
            <strong>Something inside DCMM broke ({when}).</strong> DCMM goes on, but it is better to close it and open it again.
          </>
        ) : ending.message ? (
          <>
            <strong>DCMM crashed ({when}).</strong> With a report it can be repaired.
          </>
        ) : (
          <>
            <strong>DCMM did not close as it should the last time.</strong> It had been opened {when}. If it crashed or hung, a report helps to repair it.
          </>
        )}
      </p>
      <Button size="sm" variant="primary" onClick={() => report({ message: about, code: "crash", at: ending.at, page: "", detail: ending.detail })}>
        Report it
      </Button>
      <Button size="sm" variant="ghost" onClick={() => void answer()}>
        Not now
      </Button>
    </div>
  );
}
