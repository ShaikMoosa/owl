import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import AreaOverlay from "./components/AreaOverlay";
import AnnotateWindow from "./components/editor/AnnotateWindow";
import "./styles/globals.css";
import "./styles/tokens.css";
import "./styles/app.css";

// Each window loads this page; the address says which one it is.
function Page() {
  const { hash } = window.location;
  if (hash === "#area") return <AreaOverlay />;
  if (hash === "#area-text") return <AreaOverlay mode="text" />;
  if (hash === "#area-all") return <AreaOverlay mode="all" />;
  const capture = /^#annotate=([0-9a-f]+)$/i.exec(hash)?.[1];
  return capture ? <AnnotateWindow outputHash={capture} /> : <App />;
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Page />
  </StrictMode>
);
