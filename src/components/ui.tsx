import { useId } from "react";
import type { ButtonHTMLAttributes, CSSProperties, InputHTMLAttributes, ReactNode } from "react";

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

export function IconButton({
  label,
  children,
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; children: ReactNode }) {
  return (
    <button type="button" aria-label={label} className={`icon-btn ${className}`.trim()} {...props}>
      {children}
    </button>
  );
}

export function TextField({
  label,
  hint,
  ...props
}: InputHTMLAttributes<HTMLInputElement> & { label: string; hint?: string }) {
  const id = useId();
  const hintId = hint ? `${id}-hint` : undefined;
  return (
    <div className="text-field">
      <label className="field-label" htmlFor={id}>{label}</label>
      <input id={id} className="field-control" aria-describedby={hintId} {...props} />
      {hint && <span id={hintId} className="field-hint">{hint}</span>}
    </div>
  );
}

export function SelectField({
  label,
  options,
  value,
  onChange
}: {
  label: string;
  options: { value: string; label: string }[];
  value: string;
  onChange: (next: string) => void;
}) {
  const id = useId();
  return (
    <div className="text-field">
      <label className="field-label" htmlFor={id}>{label}</label>
      <select id={id} className="field-control field-select" value={value} onChange={(event) => onChange(event.currentTarget.value)}>
        {options.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}
      </select>
    </div>
  );
}

export function Slider({
  label,
  value,
  min = 0,
  max = 100,
  step = 1,
  suffix = "",
  onChange
}: {
  label: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  suffix?: string;
  onChange: (next: number) => void;
}) {
  const id = useId();
  const fill = ((value - min) / (max - min)) * 100;
  return (
    <div className="slider-field">
      <div className="field-label"><label htmlFor={id}>{label}</label><output htmlFor={id}>{value}{suffix}</output></div>
      <input
        id={id}
        className="range-control"
        type="range"
        style={{ "--fill": `${fill}%` } as CSSProperties}
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(event) => onChange(Number(event.currentTarget.value))}
      />
    </div>
  );
}

export function Toast({ message, tone = "success" }: { message: string; tone?: "success" | "danger" }) {
  return (
    <div className={`toast toast--${tone}`} role="status">
      <Icon name={tone === "success" ? "check" : "x"} size={14} />
      <span>{message}</span>
    </div>
  );
}
