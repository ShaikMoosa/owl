import type { ButtonHTMLAttributes, ReactNode } from "react";

export function OwlMark({ small = false }: { small?: boolean }) {
  return (
    <span className={small ? "owl-mark owl-mark--sm" : "owl-mark"} aria-hidden="true">
      <i />
      <i />
      <b />
    </span>
  );
}

type ButtonVariant = "primary" | "surface" | "ghost" | "paper";

export function Button({
  variant = "surface",
  size = "md",
  icon,
  children,
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: ButtonVariant;
  size?: "sm" | "md" | "lg";
  icon?: ReactNode;
}) {
  return (
    <button className={`btn btn--${variant} btn--${size} ${className}`.trim()} {...props}>
      {icon}
      {children}
    </button>
  );
}

export function Switch({
  checked,
  onChange,
  label
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      className="switch"
      onClick={() => onChange(!checked)}
    />
  );
}

export function Badge({
  tone = "neutral",
  children
}: {
  tone?: "neutral" | "blue" | "green" | "amber";
  children: ReactNode;
}) {
  return <span className={`badge badge--${tone}`}>{children}</span>;
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="kbd">{children}</kbd>;
}

export type IconName =
  | "video"
  | "camera"
  | "settings"
  | "copy"
  | "crop"
  | "pencil"
  | "search"
  | "microphone"
  | "cloud"
  | "lock"
  | "upload"
  | "clock"
  | "check"
  | "plus"
  | "x"
  | "dots"
  | "stopwatch"
  | "volume"
  | "keyboard"
  | "photo"
  | "home"
  | "folder"
  | "eye"
  | "share";

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} aria-hidden="true">
      <use href={`/icons.svg#ic-tabler-${name}-outline`} />
    </svg>
  );
}

export function SectionLabel({ children }: { children: ReactNode }) {
  return <div className="section-label">{children}</div>;
}
