import "./assets/styles/main.css";
import { invoke } from "@tauri-apps/api/core";
import { createApp } from "vue";
import App from "./App.vue";
import { i18n } from "./i18n";

const app = createApp(App);

function msgFromUnknown(err: unknown): string {
  if (err instanceof Error) return `${err.name}: ${err.message}\n${err.stack ?? ""}`;
  try {
    return typeof err === "string" ? err : JSON.stringify(err);
  } catch {
    return String(err);
  }
}

async function logRuntime(scope: string, message: string, isError = true) {
  const line = `[frontend:${scope}] ${message}`;
  if (isError) console.error(line);
  else console.log(line);
  try {
    await invoke("debug_log", { scope: `frontend.${scope}`, message: line, isError });
  } catch {
    // noop: logging should never break app flow
  }
}

app.config.errorHandler = (err, instance, info) => {
  const componentName =
    (instance?.$options?.name as string | undefined) ||
    (instance?.$options?.__name as string | undefined) ||
    "anonymous";
  void logRuntime("vue.error", `component=${componentName}; info=${info}; error=${msgFromUnknown(err)}`);
};

window.addEventListener("error", (ev) => {
  void logRuntime("window.error", `${ev.message} @ ${ev.filename}:${ev.lineno}:${ev.colno}`);
});

window.addEventListener("unhandledrejection", (ev) => {
  void logRuntime("window.unhandledrejection", msgFromUnknown(ev.reason));
});

app.use(i18n);
app.mount("#app");
