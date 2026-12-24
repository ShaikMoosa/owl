import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import AreaOverlay from "./components/AreaOverlay";
import "./styles/globals.css";
import "./styles/tokens.css";
import "./styles/app.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {window.location.hash === "#area" ? <AreaOverlay /> : <App />}
  </StrictMode>
);
