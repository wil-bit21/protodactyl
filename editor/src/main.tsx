import { render } from "preact";
import "./theme.css";
import "./shell/shell.css";
import "./panels/panels.css";
import { App } from "./app";
import { installHistoryKeys } from "./history";
import { handleMessage, loadHistory, loadProject, markAuthFailed, setLive, startRouting } from "./store";
import { startRendererSync } from "./session";
import { installTheme } from "./theme-mode";
import { connect, socketUrl } from "./ws";

installTheme();
startRouting();
startRendererSync();
installHistoryKeys();
void loadProject();
void loadHistory();
connect({
  url: socketUrl(),
  onLive: setLive,
  onAuthFailed: markAuthFailed,
  checkAuth: async () => {
    try {
      const response = await fetch("/api/ping", { credentials: "same-origin" });
      return response.status === 403;
    } catch {
      return false;
    }
  },
  onMessage: (message) => {
    void handleMessage(message);
  },
});

render(<App />, document.getElementById("app")!);
