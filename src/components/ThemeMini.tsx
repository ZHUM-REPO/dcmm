// DCMM in miniature, in the colors of a theme.

import type { CSSProperties } from "react";
import { type Theme, themeVariables } from "../lib/themes";

export function ThemeMini({ theme }: { theme: Theme }) {
  return (
    <div className="theme-mini" style={themeVariables(theme) as CSSProperties}>
      <div className="mini-side">
        <span className="mini-logo" />
        <span className="mini-nav active" />
        <span className="mini-nav" />
        <span className="mini-nav" />
        <span className="mini-launch" />
      </div>
      <div className="mini-main">
        <span className="mini-title">Aa</span>
        <div className="mini-cards">
          <span />
          <span />
          <span />
        </div>
        <div className="mini-row">
          <span className="mini-line" />
          <span className="mini-toggle" />
        </div>
        <div className="mini-row">
          <span className="mini-line short" />
          <span className="mini-toggle off" />
        </div>
      </div>
    </div>
  );
}
