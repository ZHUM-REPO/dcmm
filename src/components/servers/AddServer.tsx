// A server for one's own list: a new one, or other details for one in it.

import { useState } from "react";
import { bareAddress, isCard, isRelay, isSecretPage } from "../../lib/serverAddress";
import { useApp } from "../../store/app";
import { Button, Modal } from "../ui";

export interface Typed {
  address: string;
  name: string;
  /** It asks for a password. Only one behind relays cannot say so itself. */
  password: boolean;
}

interface Props {
  /** The one that is changed. */
  before?: Typed;
  /** Whether it is in the list now. */
  onSave: (typed: Typed) => Promise<boolean>;
  onClose: () => void;
}

/** What an address is, and what comes with it. */
function about(address: string): string {
  if (isSecretPage(address)) return "The server's card on a secret page: whoever has this link finds the server, so DCMM keeps it out of its log and of problem reports. DCMM reads the card each time you join, so this stays right.";
  if (isCard(address)) return "The address of the server's card: a small file in which the host keeps where the server is now. DCMM reads it each time you join, so this stays right.";
  if (!isRelay(address)) {
    return "A name or an IP, with port 27015 if you give none; a Steam address such as [A:1:3481551874:53236]; or the https address of the server's card, if the host gave you one.";
  }
  if (address.startsWith("[A:")) return "A Steam address: Valve's relays bring you to the server. It gets a new one at every start, so ask the host for it again when you cannot get there.";
  return "A Steam address that stays the same: Valve's relays bring you to the server.";
}

export function AddServer({ before, onSave, onClose }: Props) {
  const busy = useApp((s) => s.busy["server-add"]);
  const [address, setAddress] = useState(before?.address ?? "");
  const [name, setName] = useState(before?.name ?? "");
  const [password, setPassword] = useState(before?.password ?? false);
  const bare = bareAddress(address);
  const relay = isRelay(bare);
  const send = async () => {
    if (bare && (await onSave({ address, name, password: relay && password }))) onClose();
  };
  return (
    <Modal
      size="sm"
      sticky
      title={before ? `Change "${before.name}"` : "Add a server"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          {/* A submit button for the form below, so Enter in either field adds the server. */}
          <Button variant="primary" type="submit" form="server-add-form" busy={busy} disabled={!bare}>
            {before ? "Save" : "Add"}
          </Button>
        </>
      }
    >
      <form
        id="server-add-form"
        className="col"
        onSubmit={(e) => {
          e.preventDefault();
          void send();
        }}
      >
        <label className="field">
          <span className="field-label">Address</span>
          <input className="input mono" autoFocus spellCheck={false} placeholder="203.0.113.10:27015, [A:1:…] or https://…" value={address} onChange={(e) => setAddress(e.target.value)} />
          <span className="field-hint">{about(bare)}</span>
        </label>
        <label className="field">
          <span className="field-label">Name (optional)</span>
          <input className="input" maxLength={60} placeholder="Shown in the list" value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        {relay && (
          <label className="confirm-tick">
            <input type="checkbox" checked={password} onChange={(e) => setPassword(e.target.checked)} />
            This server has a password. DCMM asks for it when you join.
          </label>
        )}
      </form>
    </Modal>
  );
}
