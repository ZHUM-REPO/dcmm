// What the store does with NSFW mods: a button with the choice, and a list of
// three to choose from.

import { ChevronDown, Eye, EyeOff } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { Button } from "./ui";

export type NsfwChoice = "show" | "hide" | "only";

interface NsfwListProps {
  value: NsfwChoice;
  /** The settings blur the pictures of what is shown. */
  blurred: boolean;
  onChange: (value: NsfwChoice) => void;
}

const CHOICES: { value: NsfwChoice; label: string }[] = [
  { value: "show", label: "NSFW Shown" },
  { value: "hide", label: "NSFW Hidden" },
  { value: "only", label: "NSFW Only" },
];

export function NsfwList({ value, blurred, onChange }: NsfwListProps) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const about: Record<NsfwChoice, string> = {
    show: blurred ? "Listed with the others, pictures blurred" : "Listed with the others",
    hide: "Left out of the store",
    only: blurred ? "Nothing else, pictures blurred" : "Nothing else",
  };

  useEffect(() => {
    if (!open) return;
    list.current?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
    const away = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", away);
    return () => window.removeEventListener("mousedown", away);
  }, [open]);

  const close = () => {
    setOpen(false);
    box.current?.querySelector<HTMLElement>("button")?.focus();
  };
  const onKey = (e: ReactKeyboardEvent) => {
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (step !== 0) {
      e.preventDefault();
      const items = [...(list.current?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])];
      const at = items.indexOf(document.activeElement as HTMLElement);
      items[(at + step + items.length) % items.length]?.focus();
    } else if (e.key === "Escape") {
      e.stopPropagation();
      close();
    } else if (e.key === "Tab") setOpen(false);
  };

  return (
    <div className="nsfw-list" ref={box}>
      <Button
        icon={value === "hide" ? <EyeOff size={15} aria-hidden /> : <Eye size={15} aria-hidden />}
        aria-haspopup="menu"
        aria-expanded={open}
        title="NSFW mods in the store, until you close DCMM. What it starts with is in Settings > Privacy & Content."
        onClick={() => setOpen((was) => !was)}
      >
        {CHOICES.find((c) => c.value === value)?.label}
        <ChevronDown size={14} aria-hidden />
      </Button>
      {open && (
        <div className="menu" role="menu" aria-label="NSFW mods in the store" ref={list} onKeyDown={onKey}>
          {CHOICES.map((choice) => (
            <button
              key={choice.value}
              type="button"
              role="menuitemradio"
              aria-checked={choice.value === value}
              className="menu-item"
              onClick={() => {
                close();
                if (choice.value !== value) onChange(choice.value);
              }}
            >
              <span className="radio-dot" aria-hidden />
              <span className="nsfw-choice">
                <span>{choice.label}</span>
                <span className="muted small">{about[choice.value]}</span>
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
