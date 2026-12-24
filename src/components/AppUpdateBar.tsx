// The bar under the title bar: a newer DCMM is downloaded and waits for a
// restart. The status bar and Settings say it too, but there it is easy to
// overlook, and then a copy seems to be stuck on its old version.

import { Download } from "lucide-react";
import { plural } from "../lib/format";
import { useApp } from "../store/app";
import { activeDownloads } from "../store/selectors";
import { Button } from "./ui";

export function AppUpdateBar() {
  const status = useApp((s) => s.appUpdate);
  const later = useApp((s) => s.appUpdateLater);
  const putOff = useApp((s) => s.putOffAppUpdate);
  const install = useApp((s) => s.installAppUpdate);
  const busy = useApp((s) => s.busy["app-update-install"]);
  const downloads = useApp((s) => activeDownloads(s.downloads));
  if (status?.phase !== "ready" || !status.version || later === status.version) return null;
  return (
    <div className="game-update-bar done app-update-bar" role="status">
      <Download size={15} aria-hidden />
      <p className="grow">
        <strong>DCMM {status.version} is ready.</strong> You are using {status.current}.{" "}
        {downloads > 0 ? `Restarting takes a few seconds and pauses ${plural(downloads, "download")}.` : "Restarting takes a few seconds."}
      </p>
      <Button size="sm" variant="primary" busy={busy} onClick={() => void install()}>
        Restart now
      </Button>
      <Button size="sm" variant="ghost" title="It is installed the next time you start DCMM" onClick={putOff}>
        Later
      </Button>
    </div>
  );
}
