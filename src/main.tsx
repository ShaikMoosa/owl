import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import RecoveryWindow from "./components/RecoveryWindow";
import AreaOverlay from "./components/AreaOverlay";
import EditorWindow from "./components/editor/EditorWindow";
import "./styles/globals.css";
import "./styles/tokens.css";
import "./styles/app.css";

// Each window loads this page; the address says which one it is.
function Page() {
  const { hash } = window.location;
  if (hash === "#recovery") return <RecoveryWindow />;
  if (hash === "#area") return <AreaOverlay />;
  if (hash === "#area-text") return <AreaOverlay mode="text" />;
  if (hash === "#area-all") return <AreaOverlay mode="all" />;
  if (hash === "#area-window") return <AreaOverlay mode="window" />;
  // A capture's name, or why the editor has none.
  const editor = /^#annotate=([0-9a-f]+|empty|missing|error)$/i.exec(hash)?.[1];
  return editor ? <EditorWindow address={editor} /> : <App />;
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Page />
  </StrictMode>
);
