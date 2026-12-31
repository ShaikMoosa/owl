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

const TOOLS: { name: string; icon: string; tool?: Tool }[] = [
  { name: "Select", icon: pointer, tool: "select" },
  { name: "Box", icon: square, tool: "box" },
  { name: "Filled box", icon: squarefill, tool: "filledBox" },
  { name: "Ellipse", icon: circle, tool: "ellipse" },
  { name: "Line", icon: line, tool: "line" },
  { name: "Arrow", icon: arrow, tool: "arrow" },
  { name: "Text", icon: text },
  { name: "Pixelate", icon: pixelate },
  { name: "Spotlight", icon: spotlight },
  { name: "Counter", icon: counter },
  { name: "Pencil", icon: pencil },
  { name: "Highlighter", icon: highlighter }
];

export type PopoverName = "color" | "width" | "style";

export default function Toolbar({ tool, onTool, arrowStyle, color, width, popover, onPopover, popovers, onSaveAs, window }: {
  tool: Tool;
  onTool: (tool: Tool) => void;
  /** The style button shows an arrow while arrows are what it styles. */
  arrowStyle: boolean;
  color: string;
  width: number;
  popover: PopoverName | null;
  onPopover: (name: PopoverName | null) => void;
  popovers: Record<PopoverName, ReactNode>;
  onSaveAs: () => void;
  window: { minimize: () => void; toggleMaximize: () => void; close: () => void };
}) {
  const trigger = (name: PopoverName, label: string, className: string, content: ReactNode) => (
    <>
      <button
        type="button"
        className={`annotate-menu ${className}`}
        aria-label={label}
        title={label}
        aria-expanded={popover === name}
        onClick={() => onPopover(popover === name ? null : name)}
      >
        {content}
        <img src={chevdown} alt="" />
      </button>
      {popover === name && popovers[name]}
    </>
  );

  return (
    <header className="annotate-toolbar" data-tauri-drag-region>
      <div className="annotate-group">
        <Unbuilt name="Crop" icon={crop} />
        <Unbuilt name="Combine" icon={combine} />
        <Unbuilt name="Background" icon={background} />
      </div>
      <div className="annotate-group" role="toolbar" aria-label="Tools">
        {TOOLS.map((item) => {
          const choice = item.tool;
          return choice === undefined ? (
            <Unbuilt key={item.name} name={item.name} icon={item.icon} />
          ) : (
            <button
              key={item.name}
              type="button"
              className="annotate-tool"
              aria-label={item.name}
              title={item.name}
              aria-pressed={tool === choice}
              onClick={() => onTool(choice)}
            >
              <img src={item.icon} alt="" />
            </button>
          );
        })}
      </div>
      {trigger("color", "Color", "annotate-color-button", <span className="annotate-dot" style={{ background: color }} />)}
      {trigger("width", "Width", "annotate-width-button", <span>{width} px</span>)}
      {trigger("style", "Style", "annotate-style-button", <img src={arrowStyle ? styleArrow : styleLine} alt="" />)}
      <div className="annotate-toolbar-end" data-tauri-drag-region>
        <button type="button" className="annotate-button annotate-primary" onClick={onSaveAs}>Save as…</button>
        <div className="annotate-window-controls">
          <button type="button" aria-label="Minimize" onClick={window.minimize}><img src={windowMinimize} alt="" /></button>
          <button type="button" aria-label="Maximize" onClick={window.toggleMaximize}><img src={windowMaximize} alt="" /></button>
          <button type="button" aria-label="Close" onClick={window.close}><img src={windowClose} alt="" /></button>
        </div>
      </div>
    </header>
  );
}
