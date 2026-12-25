// Says at the start that some of DCMM's own files could not be read, and
// what is used instead. That is rare: a disk with errors, a PC that went off
// at a bad moment, or files a newer DCMM wrote.

import { formatDateTime, plural } from "../lib/format";
import type { Damage } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Modal, Notice } from "./ui";

const NAMES: Record<Damage["what"], { title: string; entry: string }> = {
  mods: { title: "The list of your mods", entry: "mod" },
  profiles: { title: "The list of your profiles", entry: "profile" },
  settings: { title: "The file with your settings", entry: "setting" },
};

function whatHappened({ what, copy, lost }: Damage): string {
  const { title, entry } = NAMES[what];
  const left = lost > 0 ? ` ${plural(lost, entry)} in it could not be read and ${lost === 1 ? "is" : "are"} missing now.` : "";
  if (copy !== null) return `${title} could not be read. DCMM uses its copy from ${formatDateTime(copy)}: what you changed after that is not in it.${left}`;
  if (lost > 0) return `${title} is damaged.${left}`;
  return `${title} could not be read and there was no copy, so DCMM starts with a new one.${what === "mods" ? " The files of your mods are still on this PC." : ""}`;
}

export function DamagedFiles() {
  const damaged = useApp((s) => s.damaged);
  const close = useApp((s) => s.closeDamaged);
  if (damaged.length === 0) return null;
  return (
    <Modal
      size="sm"
      title="DCMM's own files were damaged"
      onClose={close}
      footer={
        <Button variant="primary" autoFocus onClick={close}>
          OK
        </Button>
      }
    >
      <div className="col">
        {damaged.map((one) => (
          <Notice key={one.what} tone="warning">
            {whatHappened(one)}
            <div className="faint small">
              Kept for a look: <span className="mono">{one.kept}</span>
            </div>
          </Notice>
        ))}
      </div>
    </Modal>
  );
}
