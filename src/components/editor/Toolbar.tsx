import type { ReactNode } from "react";
import type { Tool } from "../../lib/annotate";
import arrow from "../../assets/annotate/arrow.svg";
import background from "../../assets/annotate/background.svg";
import chevdown from "../../assets/annotate/chevdown.svg";
import circle from "../../assets/annotate/circle.svg";
import combine from "../../assets/annotate/combine.svg";
import counter from "../../assets/annotate/counter.svg";
import crop from "../../assets/annotate/crop.svg";
import highlighter from "../../assets/annotate/highlighter.svg";
import line from "../../assets/annotate/line.svg";
import pencil from "../../assets/annotate/pencil.svg";
import pixelate from "../../assets/annotate/pixelate.svg";
import pointer from "../../assets/annotate/pointer.svg";
import spotlight from "../../assets/annotate/spotlight.svg";
import square from "../../assets/annotate/square.svg";
import squarefill from "../../assets/annotate/squarefill.svg";
import styleArrow from "../../assets/annotate/style-arrow.svg";
import styleLine from "../../assets/annotate/style-line.svg";
import text from "../../assets/annotate/text.svg";
import windowClose from "../../assets/annotate/window-close.svg";
import windowMaximize from "../../assets/annotate/window-maximize.svg";
import windowMinimize from "../../assets/annotate/window-minimize.svg";

/** A control the design has and this build does not: shown, and says so. */
export function Unbuilt({ name, icon, className = "annotate-tool", children }: {
  name: string; icon?: string; className?: string; children?: ReactNode;
}) {
  return (
    <button type="button" className={className} disabled aria-label={name} title={`${name} — not in this build yet`}>
      {icon !== undefined && <img src={icon} alt="" />}
      {children}
    </button>
  );
}

const TOOLS: { name: string; icon: string; tool: Tool }[] = [
  { name: "Select", icon: pointer, tool: "select" },
  { name: "Box", icon: square, tool: "box" },
  { name: "Filled box", icon: squarefill, tool: "filledBox" },
  { name: "Ellipse", icon: circle, tool: "ellipse" },
  { name: "Line", icon: line, tool: "line" },
  { name: "Arrow", icon: arrow, tool: "arrow" },
  { name: "Text", icon: text, tool: "text" },
  { name: "Pixelate", icon: pixelate, tool: "redact" },
  { name: "Spotlight", icon: spotlight, tool: "spotlight" },
  { name: "Counter", icon: counter, tool: "counter" },
  { name: "Pencil", icon: pencil, tool: "pencil" },
  { name: "Highlighter", icon: highlighter, tool: "highlighter" }
];

const STYLE_ICONS = { arrow: styleArrow, line: styleLine, redact: pixelate, text, counter, spotlight };

export type PopoverName = "color" | "width" | "style";
/** One toolbar menu; `disabled` when the tool in hand ignores it. */
export type Menu = { name: string; disabled: boolean };

export default function Toolbar({ tool, onTool, cropping, onCrop, styleIcon, color, size, menus, popover, onPopover, popovers, onSaveAs, unsaved = false, idle = false, window }: {
  /** The drawing is not all in a file. */
  unsaved?: boolean;
  /** There is no picture: everything but the window's own buttons is off. */
  idle?: boolean;
  tool: Tool;
  onTool: (tool: Tool) => void;
  cropping: boolean;
  onCrop: () => void;
  /** What the style button shows for the thing it styles. */
  styleIcon: keyof typeof STYLE_ICONS;
  color: string;
  /** What the size button reads: a width, a text size, a strength or a dim. */
  size: string;
  menus: Record<PopoverName, Menu>;
  popover: PopoverName | null;
  onPopover: (name: PopoverName | null) => void;
  popovers: Record<PopoverName, ReactNode>;
  onSaveAs: () => void;
  window: { minimize: () => void; toggleMaximize: () => void; close: () => void };
}) {
  const trigger = (name: PopoverName, className: string, content: ReactNode) => (
    <>
      <button
        type="button"
        className={`annotate-menu ${className}`}
        aria-label={menus[name].name}
        title={menus[name].disabled ? `${menus[name].name} — does not apply to this tool` : menus[name].name}
        disabled={menus[name].disabled}
        aria-expanded={popover === name}
        onClick={() => onPopover(popover === name ? null : name)}
      >
        {content}
        <img src={chevdown} alt="" />
      </button>
      {popover === name && !menus[name].disabled && popovers[name]}
    </>
  );

  return (
    <header className="annotate-toolbar" data-tauri-drag-region>
      <fieldset className="annotate-idle" disabled={idle}>
      <div className="annotate-group">
        <button type="button" className="annotate-tool" aria-label="Crop" title="Crop" aria-pressed={cropping} onClick={onCrop}>
          <img src={crop} alt="" />
        </button>
        <Unbuilt name="Combine" icon={combine} />
        <Unbuilt name="Background" icon={background} />
      </div>
      <div className="annotate-group" role="toolbar" aria-label="Tools">
        {TOOLS.map((item) => (
          <button
            key={item.name}
            type="button"
            className="annotate-tool"
            aria-label={item.name}
            title={item.name}
            aria-pressed={tool === item.tool}
            onClick={() => onTool(item.tool)}
          >
            <img src={item.icon} alt="" />
          </button>
        ))}
      </div>
      {trigger("color", "annotate-color-button", <span className="annotate-dot" style={{ background: color }} />)}
      {trigger("width", "annotate-width-button", <span>{size}</span>)}
      {trigger("style", "annotate-style-button", <img src={STYLE_ICONS[styleIcon]} alt="" />)}
      </fieldset>
      <div className="annotate-toolbar-end" data-tauri-drag-region>
        <button
          type="button"
          className="annotate-button annotate-primary annotate-save"
          disabled={idle}
          title={unsaved ? "Unsaved changes" : undefined}
          onClick={onSaveAs}
        >
          Save as…
          {unsaved && <span className="annotate-unsaved-dot" aria-hidden />}
        </button>
        <div className="annotate-window-controls">
          <button type="button" aria-label="Minimize" onClick={window.minimize}><img src={windowMinimize} alt="" /></button>
          <button type="button" aria-label="Maximize" onClick={window.toggleMaximize}><img src={windowMaximize} alt="" /></button>
          <button type="button" aria-label="Close" onClick={window.close}><img src={windowClose} alt="" /></button>
        </div>
      </div>
    </header>
  );
}
