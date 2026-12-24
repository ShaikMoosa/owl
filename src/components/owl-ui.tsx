import type { ButtonHTMLAttributes, ReactNode } from "react";
import { Button as UiButton } from "@/components/ui/button";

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

const VARIANTS = { primary: "default", surface: "secondary", ghost: "outline", paper: "secondary" } as const;

/** The workbench's button names mapped onto the shared shadcn button. */
export function Button({
  variant = "surface",
  size = "md",
  icon,
  children,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: ButtonVariant;
  size?: "sm" | "md" | "lg";
  icon?: ReactNode;
}) {
  return (
    <UiButton variant={VARIANTS[variant]} size={size === "md" ? "default" : size} {...props}>
      {icon}
      {children}
    </UiButton>
  );
}

export type IconName = "crop" | "photo" | "stopwatch";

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

