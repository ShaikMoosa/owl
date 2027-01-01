import { ScanText } from "lucide-react";
import cloud from "../../assets/annotate/cloud.svg";
import copy from "../../assets/annotate/copy.svg";
import grip from "../../assets/annotate/grip.svg";
import layersIcon from "../../assets/annotate/layers.svg";
import pin from "../../assets/annotate/pin.svg";
import share from "../../assets/annotate/share.svg";
import updown from "../../assets/annotate/updown.svg";
import { Unbuilt } from "./Toolbar";

export type Zoom = number | "fit";

export default function BottomBar({ zoom, fitPercent, onZoom, status, canCopy, onCopy, onCopyText, layers, onLayers }: {
  zoom: Zoom;
  fitPercent: number;
  onZoom: (zoom: Zoom) => void;
  status: string;
  canCopy: boolean;
  onCopy: () => void;
  onCopyText: () => void;
  layers: boolean;
  onLayers: () => void;
}) {
  return (
    <footer className="annotate-bottom">
      <span className="annotate-select">
        <select aria-label="Zoom" value={zoom} onChange={(event) => onZoom(event.target.value === "fit" ? "fit" : Number(event.target.value))}>
          <option value="fit">{fitPercent === 100 ? "100%" : `Fit ${fitPercent}%`}</option>
          {[0.25, 0.5, ...(fitPercent === 100 ? [] : [1]), 2].map((value) => (
            <option key={value} value={value}>{value * 100}%</option>
          ))}
        </select>
        <img src={updown} alt="" />
      </span>
      <p className="annotate-status" aria-live="polite">{status}</p>
      <Unbuilt className="annotate-drag" name="Drag Me">
        <img src={grip} alt="" />
        <span>Drag Me</span>
        <img src={grip} alt="" />
      </Unbuilt>
      <div className="annotate-group annotate-outputs">
        <button type="button" className="annotate-tool" aria-label="Layers" title="Layers" aria-pressed={layers} onClick={onLayers}>
          <img src={layersIcon} alt="" />
        </button>
        <Unbuilt name="Share" icon={share} />
        <Unbuilt name="Pin" icon={pin} />
        <button type="button" className="annotate-tool" aria-label="Copy" title="Copy (Ctrl+C)" disabled={!canCopy} onClick={onCopy}>
          <img src={copy} alt="" />
        </button>
        <button type="button" className="annotate-tool" aria-label="Copy text" title="Copy text" disabled={!canCopy} onClick={onCopyText}>
          <ScanText size={16} />
        </button>
        <Unbuilt name="Upload" icon={cloud} />
      </div>
    </footer>
  );
}
