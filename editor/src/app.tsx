import { TopBar } from "./shell/TopBar";
import { StatusBar } from "./shell/StatusBar";
import { ContextMenu } from "./shell/ContextMenu";
import { ScreenCanvas } from "./panels/Canvas";
import { Compare, CompareFindings } from "./panels/Compare";
import { Flows } from "./panels/Flows";
import { ImportPanel, Imports } from "./panels/Imports";
import { Inspector } from "./panels/Inspector";
import { ComponentCanvas } from "./panels/ComponentCanvas";
import { ComponentInspector } from "./panels/ComponentInspector";
import { LeftTabs } from "./panels/LeftTabs";
import { Screens } from "./panels/Screens";
import { Tokens } from "./panels/Tokens";
import { rendererError } from "./session";
import { view } from "./store";

export function App() {
  return (
    <div class="shell">
      <TopBar />
      <div class="workspace">
        <aside class="left">
          <Screens />
          <LeftTabs />
        </aside>
        <main class="center" data-testid="canvas">
          {view.value === "flows" ? <Flows /> : view.value === "compare" ? <Compare /> : view.value === "import" ? <Imports /> : view.value === "tokens" ? <Tokens /> : view.value === "component" ? <ComponentCanvas /> : <ScreenCanvas />}
          {rendererError.value && (
            <div class="canvas-error" data-testid="renderer-error">
              {rendererError.value}
            </div>
          )}
        </main>
        {view.value === "compare" ? (
          <aside class="right" data-testid="report-aside">
            <CompareFindings />
          </aside>
        ) : view.value === "import" ? (
          <aside class="right" data-testid="report-aside">
            <ImportPanel />
          </aside>
        ) : view.value === "component" ? (
          <aside class="right" data-testid="inspector">
            <div class="panel-head label">Properties</div>
            <ComponentInspector />
          </aside>
        ) : (
          <aside class="right" data-testid="inspector">
            <div class="panel-head label">Properties</div>
            <Inspector />
          </aside>
        )}
      </div>
      <StatusBar />
      <ContextMenu />
    </div>
  );
}
