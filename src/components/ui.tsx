// Small building blocks shared by every page.

import { ImageOff, Loader2, X } from "lucide-react";
import {
  useEffect,
  useId,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type ReactNode,
} from "react";
import { isTauri, windowAction } from "../lib/api";
import { logger } from "../lib/log";
import { openWindow } from "../lib/topWindow";

type ButtonVariant = "default" | "primary" | "ghost" | "danger";

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: "sm" | "md";
  icon?: ReactNode;
  busy?: boolean;
}

export function Button({
  variant = "default",
  size = "md",
  icon,
  busy = false,
  children,
  className = "",
  disabled,
  type = "button",
  ...rest
}: ButtonProps) {
  const classes = ["btn", variant !== "default" && `btn-${variant}`, size === "sm" && "btn-sm", !children && "btn-icon", className]
    .filter(Boolean)
    .join(" ");
  return (
    <button type={type} className={classes} disabled={disabled || busy} aria-busy={busy} {...rest}>
      {busy ? <Loader2 size={15} className="spin" aria-hidden /> : icon}
      {children && <span>{children}</span>}
    </button>
  );
}

/** For screens shown instead of the normal frame (start-up failure, a crash
 *  of the whole interface): the window has no native close button, so they
 *  offer one. Not shown in the browser preview. */
export function CloseWindowButton() {
  if (!isTauri) return null;
  return (
    <Button
      onClick={() => {
        windowAction("close").catch((e: unknown) => logger.error("the window could not be closed", e));
      }}
    >
      Close DCMM
    </Button>
  );
}

export function Spinner({ label }: { label?: string }) {
  return (
    <div className="spinner-box" role="status">
      <Loader2 size={22} className="spin" aria-hidden />
      {label && <span>{label}</span>}
    </div>
  );
}

interface ToggleProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
}

/** Accessible on/off switch. `label` is read by screen readers. */
export function Toggle({ checked, onChange, label, disabled }: ToggleProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      title={label}
      disabled={disabled}
      className={`toggle${checked ? " on" : ""}`}
      onClick={(e) => {
        e.stopPropagation();
        onChange(!checked);
      }}
    >
      <span className="toggle-knob" />
    </button>
  );
}

type BadgeTone = "muted" | "accent" | "success" | "warning" | "danger" | "info";

export function Badge({ tone = "muted", children, title }: { tone?: BadgeTone; children: ReactNode; title?: string }) {
  return (
    <span className={`badge badge-${tone}`} title={title}>
      {children}
    </span>
  );
}

interface EmptyProps {
  icon?: ReactNode;
  title: string;
  children?: ReactNode;
  actions?: ReactNode;
  /** Centre the message in the page. */
  tall?: boolean;
}

export function Empty({ icon, title, children, actions, tall }: EmptyProps) {
  return (
    <div className={`empty${tall ? " empty-tall" : ""}`}>
      {icon && <div className="empty-icon">{icon}</div>}
      <h3>{title}</h3>
      {children && <p>{children}</p>}
      {actions && <div className="row center">{actions}</div>}
    </div>
  );
}

export function Progress({ value, tone = "accent" }: { value: number | null; tone?: "accent" | "success" | "danger" }) {
  const indeterminate = value === null;
  return (
    <div
      className={`progress progress-${tone}${indeterminate ? " indeterminate" : ""}`}
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={indeterminate ? undefined : Math.round(value * 100)}
    >
      <div className="progress-bar" style={indeterminate ? undefined : { width: `${Math.min(100, Math.max(0, value * 100))}%` }} />
    </div>
  );
}

interface ThumbProps {
  src: string | null | undefined;
  alt: string;
  /** Blur until hovered (mature content). */
  blur?: boolean;
  className?: string;
}

/** Image with a neutral placeholder when it is missing or fails to load. */
export function Thumb({ src, alt, blur = false, className = "" }: ThumbProps) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [src]);
  return (
    <div className={`thumb${blur ? " thumb-blur" : ""} ${className}`}>
      {src && !failed ? (
        <img src={src} alt={alt} loading="lazy" decoding="async" draggable={false} referrerPolicy="no-referrer" onError={() => setFailed(true)} />
      ) : (
        <div className="thumb-empty" role="img" aria-label={alt}>
          <ImageOff size={22} aria-hidden />
        </div>
      )}
    </div>
  );
}

interface ModalProps {
  title: ReactNode;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  size?: "sm" | "md" | "lg" | "xl";
  /** Clicking the backdrop does not close (for forms that would lose input). */
  sticky?: boolean;
}

// A button that is at work is disabled, and has lost the focus by the time the
// dialog it opens is there.
let lastFocused: Element | null = null;
document.addEventListener(
  "focusin",
  (e) => {
    if (e.target instanceof Element) lastFocused = e.target;
  },
  true,
);

/** Some fields save what was typed when they are left. A dialog that is closed
 *  takes them away without that, so they are left first. */
function leaveField() {
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
}

export function Modal({ title, onClose, children, footer, size = "md", sticky = false }: ModalProps) {
  const titleId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);

  // Callers usually pass an inline function, which is a new value on every
  // render. Keeping it in a ref lets the effect below run once per dialog;
  // re-running it would move the focus away from the field being typed in.
  const closeRef = useRef(onClose);
  useEffect(() => {
    closeRef.current = onClose;
  });

  // What had the focus before the dialog appeared. Read on the first render,
  // because a field with autoFocus takes the focus before effects run.
  const openerRef = useRef<Element | null | undefined>(undefined);
  if (openerRef.current === undefined) openerRef.current = document.activeElement === document.body ? lastFocused : document.activeElement;
  // Where the focus was inside the dialog when the effect was last torn down
  // (React mounts effects twice in development); it is given back.
  const resumeRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const place = openWindow(dialog);
    if (!dialog.contains(document.activeElement)) {
      const resume = resumeRef.current;
      (resume && dialog.contains(resume) ? resume : dialog).focus();
    }
    const onKey = (e: KeyboardEvent) => {
      // A confirmation shown above another dialog must not close both.
      if (e.key === "Escape" && place.isTop()) {
        e.stopPropagation();
        leaveField();
        closeRef.current();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      const focused = document.activeElement;
      resumeRef.current = focused instanceof HTMLElement && dialog.contains(focused) ? focused : null;
      // Only then can what is under it have the focus again.
      place.close();
      const opener = openerRef.current;
      if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
    };
  }, []);

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: a click beside the dialog closes it; so do Escape and its button
    <div
      // Large dialogs hold content that grows (file lists, loaded details).
      // Pinned to the top they grow downwards; centred, every change would
      // move the header and the fields away from under the pointer.
      className={size === "lg" || size === "xl" ? "modal-backdrop modal-backdrop-top" : "modal-backdrop"}
      onMouseDown={(e) => {
        if (e.target !== e.currentTarget || sticky) return;
        leaveField();
        onClose();
      }}
    >
      <div
        ref={dialogRef}
        className={`modal modal-${size}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={titleId}>{title}</h2>
          <button type="button" className="btn btn-ghost btn-icon" aria-label="Close" onClick={onClose}>
            <X size={18} aria-hidden />
          </button>
        </header>
        <div className="modal-body">{children}</div>
        {footer && <footer className="modal-foot">{footer}</footer>}
      </div>
    </div>
  );
}

interface FieldProps {
  label: string;
  hint?: ReactNode;
  children: ReactNode;
  inline?: boolean;
}

export function Field({ label, hint, children, inline = false }: FieldProps) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the control is among the children
    <label className={`field${inline ? " field-inline" : ""}`}>
      <span className="field-text">
        <span className="field-label">{label}</span>
        {hint && <span className="field-hint">{hint}</span>}
      </span>
      <span className="field-control">{children}</span>
    </label>
  );
}

interface SegmentedProps<T extends string> {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  label: string;
}

export function Segmented<T extends string>({ value, options, onChange, label }: SegmentedProps<T>) {
  return (
    <div className="segmented" role="radiogroup" aria-label={label}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          className={option.value === value ? "active" : ""}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

export function PageHead({ title, sub, actions }: { title: string; sub?: ReactNode; actions?: ReactNode }) {
  return (
    <div className="page-head">
      <div>
        <h1>{title}</h1>
        {sub && <p className="muted">{sub}</p>}
      </div>
      {actions && <div className="row wrap end">{actions}</div>}
    </div>
  );
}

/** Inline notice box. */
export function Notice({ tone = "info", children, actions }: { tone?: "info" | "warning" | "danger" | "success"; children: ReactNode; actions?: ReactNode }) {
  return (
    <div className={`notice notice-${tone}`} role={tone === "danger" ? "alert" : "status"}>
      <div className="grow">{children}</div>
      {actions && <div className="row">{actions}</div>}
    </div>
  );
}
