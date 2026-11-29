import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { token } from "./api";
import { StoreProvider } from "./store";
import "./theme.css";

token(); // keep ?token= and clear it from the address bar before anything else runs
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <StoreProvider>
      <App />
    </StoreProvider>
  </StrictMode>,
);
