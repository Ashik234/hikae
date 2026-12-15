import React from "react";
import ReactDOM from "react-dom/client";
// Stylesheets first: ui.css declares the @layer order, which must precede every legacy layer block.
import "./styles/tokens.css";
import "./styles/ui.css";
import App from "./App";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
